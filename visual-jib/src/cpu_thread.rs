use crate::messages::{ThreadToUi, UiToThread};
use cbos_image::get_os_image;
use jib_asm::InstructionList;
use jib_computer::{ComputerError, ComputerPram, JibCode, JibComputer, StopMode};
use jib_cpu::cpu::Register;
use std::sync::mpsc::{Receiver, RecvError, Sender, TryRecvError};

pub struct CpuState {
    running_prev: bool,
    settings_prev: Option<ComputerPram>,
    bootloader_prev: Option<bool>,
    step_repeat_count: i64,
    #[cfg(not(target_arch = "wasm32"))]
    run_thread: bool,
    last_code: Option<JibCode>,
    computer: JibComputer,
    breakpoint: Option<u32>,
    inst_map: InstructionList,
    rx: Receiver<UiToThread>,
    tx: Sender<ThreadToUi>,
}

impl CpuState {
    pub const THREAD_LOOP_MS: u64 = 25;

    pub fn new(rx: Receiver<UiToThread>, tx: Sender<ThreadToUi>) -> Result<Self, ComputerError> {
        let tx_copy = tx.clone();

        let mut s = Self {
            running_prev: false,
            settings_prev: None,
            bootloader_prev: None,
            step_repeat_count: 1,
            #[cfg(not(target_arch = "wasm32"))]
            run_thread: true,
            last_code: None,
            computer: JibComputer::new()?,
            inst_map: InstructionList::default(),
            breakpoint: None,
            rx,
            tx,
        };

        s.computer.set_terminal_clear_func(Some(Box::new(move || {
            tx_copy.send(ThreadToUi::ClearTerminal).unwrap()
        })));

        s.computer.set_disk_filesystem(get_os_image()?)?;
        s.computer.use_bootloader(true)?;

        s.tx.send(ThreadToUi::BootloaderState(s.computer.using_bootloader()))
            .unwrap();
        s.tx.send(ThreadToUi::PramSettings(s.computer.get_pram_settings()))
            .unwrap();

        Ok(s)
    }

    fn get_inst_history(&self) -> Vec<String> {
        self.computer
            .get_inst_history()
            .into_iter()
            .map(|(pc, inst)| {
                format!(
                    "0x{pc:08x} = {}",
                    self.inst_map
                        .get_display_inst(inst)
                        .unwrap_or("??".to_string())
                )
            })
            .collect::<Vec<_>>()
    }

    fn reset(&mut self) -> Result<(), ComputerError> {
        self.computer.reset(self.last_code.as_ref())?;
        Ok(())
    }

    fn handle_msg(&mut self, msg: UiToThread) -> Option<ThreadToUi> {
        fn inner_handler(
            state: &mut CpuState,
            msg: UiToThread,
        ) -> Result<Option<ThreadToUi>, ComputerError> {
            match msg {
                UiToThread::UseBootloader(bootloader) => {
                    state.computer.use_bootloader(bootloader)?;
                    state.bootloader_prev = Some(bootloader);
                    state.reset()?;
                    state
                        .tx
                        .send(ThreadToUi::BootloaderState(
                            state.computer.using_bootloader(),
                        ))
                        .unwrap();
                    return Ok(Some(ThreadToUi::ProcessorReset));
                }
                UiToThread::SetPramSettings(settings) => {
                    state.computer.set_pram_debug(settings.boot_debug);
                    state.settings_prev = Some(settings);
                    state
                        .tx
                        .send(ThreadToUi::PramSettings(state.computer.get_pram_settings()))
                        .unwrap();
                    return Ok(None);
                }
                UiToThread::CpuStep => {
                    if let Err(e) = state.computer.step_cpu(None, None) {
                        let msg = format!("{}\n{}", state.get_inst_history().join("\n"), e);
                        return Ok(Some(ThreadToUi::LogMessage(msg)));
                    }
                }
                UiToThread::CpuRun(set) => {
                    state.computer.set_running_request(set);
                }
                #[cfg(not(target_arch = "wasm32"))]
                UiToThread::Exit => state.run_thread = false,
                UiToThread::CpuReset => {
                    state.reset()?;
                    return Ok(Some(ThreadToUi::ProcessorReset));
                }
                UiToThread::CpuIrq(irq) => {
                    if !state.computer.trigger_irq(irq as u32)? {
                        return Ok(Some(ThreadToUi::LogMessage(format!(
                            "irq {irq} not triggered"
                        ))));
                    }
                }
                UiToThread::SetMultiplier(m) => {
                    state.step_repeat_count = 2i64.pow(m as u32);
                }
                UiToThread::SetCode(data) => {
                    state.last_code = Some(data);
                    state.reset()?;
                    return Ok(Some(ThreadToUi::ProcessorReset));
                }
                UiToThread::SerialInput(s) => match state.computer.set_serial_input(&s) {
                    Ok(true) => (),
                    Ok(false) => {
                        return Ok(Some(ThreadToUi::LogMessage(
                            "device serial input buffer full".to_string(),
                        )));
                    }
                    Err(e) => return Ok(Some(ThreadToUi::LogMessage(e.to_string()))),
                },
                UiToThread::RequestMemory(base, size) => {
                    // Send memory if needed
                    let mut resp_memory = Vec::new();
                    for i in 0..size {
                        resp_memory.push(
                            state
                                .computer
                                .memory_inspect_u8(base + i)
                                .unwrap_or_default(),
                        );
                    }
                    state
                        .tx
                        .send(ThreadToUi::ResponseMemory(base, resp_memory))
                        .unwrap();
                }
                UiToThread::DiskReset => {
                    state.computer.set_disk_filesystem(get_os_image()?)?;
                    state.reset()?;
                }
                #[cfg(not(target_arch = "wasm32"))]
                UiToThread::DiskSave => {
                    use cbfs_lib::{CbContainerOptions, ContainerHeader, save_container};

                    save_container(
                        &ContainerHeader::new(CbContainerOptions {
                            sparse: true,
                            compressed: false,
                        }),
                        &cbfs_lib::FileSystem::read_bytes(
                            &mut state.computer.get_disk_data()?.as_slice(),
                        )?,
                        std::path::Path::new("hd.cbfs"),
                    )
                    .unwrap();
                }
            }

            Ok(None)
        }

        match inner_handler(self, msg) {
            Ok(resp) => resp,
            Err(e) => Some(ThreadToUi::LogMessage(format!("error: {e}"))),
        }
    }

    pub fn process_messages(&mut self) -> Result<(), ComputerError> {
        const MSGS_PERLOOP: usize = 1000;

        if self.computer.get_running() {
            for _ in 0..MSGS_PERLOOP {
                let resp = match self.rx.try_recv() {
                    Ok(msg) => self.handle_msg(msg),
                    Err(TryRecvError::Disconnected) => panic!("disconnected!"),
                    Err(TryRecvError::Empty) => break,
                };

                if let Some(r) = &resp {
                    self.tx
                        .send(r.clone())
                        .expect("Unable to send response to main thread!");
                }
            }
        } else {
            let resp = if cfg!(not(target_arch = "wasm32")) && !self.computer.get_running() {
                match self.rx.recv() {
                    Ok(msg) => self.handle_msg(msg),
                    Err(RecvError) => panic!("receive error!"),
                }
            } else {
                match self.rx.try_recv() {
                    Ok(msg) => self.handle_msg(msg),
                    Err(TryRecvError::Empty) => return Ok(()),
                    Err(TryRecvError::Disconnected) => panic!("disconnected!"),
                }
            };

            if let Some(r) = &resp {
                self.tx
                    .send(r.clone())
                    .expect("Unable to send response to main thread!");
            }
        }

        if self.computer.get_running() {
            for _ in 0..self.step_repeat_count {
                match self.computer.step_cpu(
                    self.breakpoint,
                    Some(StopMode {
                        cancel_run: true,
                        debug: true,
                    }),
                ) {
                    Ok(true) => (),
                    Ok(false) => break,
                    Err(err) => {
                        self.computer.set_running_request(false);
                        return Err(err);
                    }
                }
            }
        } else if self.computer.get_running_requested() {
            self.computer.step_devices()?;
        }

        // Send Registers
        let rs = self.computer.get_register_state();
        self.tx
            .send(ThreadToUi::RegisterState(Box::new(rs)))
            .unwrap();

        let pc = rs.get(Register::ProgramCounter).unwrap_or_default();
        let mem = self.computer.memory_inspect_u32(pc).unwrap_or_default();

        self.tx
            .send(ThreadToUi::ProgramCounterValue(pc, mem))
            .unwrap();

        // Send CPU state
        if self.running_prev != self.computer.get_running() {
            self.running_prev = self.computer.get_running();
            self.tx
                .send(ThreadToUi::CpuRunning(self.running_prev))
                .unwrap();
        }

        // Update debug state
        let pram_current = self.computer.get_pram_settings();
        if Some(pram_current) != self.settings_prev {
            self.settings_prev = Some(pram_current);
            self.tx
                .send(ThreadToUi::PramSettings(pram_current))
                .unwrap();
        }

        // Update bootloader state
        let bootloader_current = self.computer.using_bootloader();
        if Some(bootloader_current) != self.bootloader_prev {
            self.bootloader_prev = Some(bootloader_current);
            self.tx
                .send(ThreadToUi::BootloaderState(bootloader_current))
                .unwrap();
        }

        // Check for serial output
        let char_vec = self.computer.get_serial_output_unknown();
        if !char_vec.is_empty() {
            self.tx
                .send(ThreadToUi::SerialOutput(
                    char_vec.into_iter().collect::<String>(),
                ))
                .unwrap();
        }

        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn cpu_thread(rx: Receiver<UiToThread>, tx: Sender<ThreadToUi>) {
    use std::time::{Duration, Instant};

    let mut state = match CpuState::new(rx, tx.clone()) {
        Ok(cpu) => cpu,
        Err(e) => {
            eprintln!("Error with this: {:?}", e);
            tx.send(ThreadToUi::ThreadExit).unwrap();
            return;
        }
    };

    const THREAD_DUR: Duration = Duration::from_millis(CpuState::THREAD_LOOP_MS);

    while state.run_thread {
        let t0 = Instant::now();
        if let Err(e) = state.process_messages() {
            tx.send(ThreadToUi::LogMessage(format!("Error: {e}")))
                .unwrap();
            state.computer.set_running_request(false);
        }
        let dt = Instant::now() - t0;

        if state.computer.get_running() && dt < THREAD_DUR {
            std::thread::sleep(THREAD_DUR - dt);
        }
    }

    tx.send(ThreadToUi::ThreadExit).unwrap();
}
