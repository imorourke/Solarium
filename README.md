# Solarium

<img src="doc/images/logo.png" alt="VisualSProc Program" width="100"/>

Solarium provides interfaces to provide a processor (jib), assembler (jasm), and basic high-level language (c/buoy) around a hypothetical 32-bit processor that provides a simple ISA. See the isa.tex document in the doc/ folder for more information.

Give the [demo](https://imorourke.github.io/Solarium/) a try, or check out the [documentation](https://github.com/imorourke/Solarium/releases/latest/download/isa.pdf).

## Libraries

Several libraries are provided:
* `jib/jib-cpu` implements the processor and ISA itself in a simple virtual machine
* `jib/jib-asm` implements a basic assembler
* `jib/jib-computer` implements a standard Jib computer interface with common I/O values
* `jib/jib-computer-defs` provides common computer definitions
* `jib/cbos-image` provides a standard prebuild OS image
* `cbuoy` implements the high-level language
* `cbfs/cbfs-lib` implements a FAT-style filesystem

## Programs

Programs included are listed below:
* `visual-jib` provides a visual test-bench to compile and run programs
* `jib-term` provides a terminal-based emulation running `CB/OS`
* `cbc` provides a front-end to the cbuoy compiler
* `cbfs` provides a FUSE driver for the cbfs filesystem (`cbfs/cbfs-fuse`)
* `cbfs-util` provides helpers to modify CBFS file system images (`cbfs/cbfs-util`)

<img src="doc/images/visual-jib.png" alt="VisualJib Program" width="700"/>
