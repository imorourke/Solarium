#![no_std]

//! Provides definitions for common location used in jib computers

mod param;

pub use param::ComputerPram;

/// The initial read-only data length from address 0
pub const INIT_RO_LEN: u32 = jib_cpu::cpu::Processor::BASE_HW_INT_ADDR;

/// The starting location for typical programs
pub const START_ADDR: u32 = 0x2000;

/// The stack location for kernel programs
pub const STACK_ADDR: u32 = 0x1000;

/// Overall top of the R/W memory for the computer
pub const MEMORY_TOP: u32 = 0x200000;

/// Defines the total read-write memory size
pub const MEMORY_RW_SIZE: u32 = MEMORY_TOP - INIT_RO_LEN;

/// Starting address for standard-sized devices
pub const DEVICE_START_ADDR: u32 = 0xFFFFA000;

/// The number of standard devices to support
pub const DEVICE_COUNT: usize =
    ((DEVICE_HD_START_ADDR - DEVICE_START_ADDR) / jib_cpu::device::DEVICE_MEM_SIZE) as usize;

/// Starting address for block/disk devices
pub const DEVICE_HD_START_ADDR: u32 = 0xFFFFB000;

/// Bootloader starding location
pub const BOOTLOADER_START_ADDR: u32 = 0xFFFF0000;
