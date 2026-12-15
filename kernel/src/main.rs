#![no_std]
#![no_main]

extern crate alloc;

mod clint;
mod csr;
mod elf;
mod fs;
mod mm;
mod power;
mod proc;
mod sync;
mod syscall;
mod uart;

use alloc::string::String;
use alloc::vec;
use core::arch::global_asm;
use core::panic::PanicInfo;

include!(concat!(env!("OUT_DIR"), "/initramfs.rs"));

global_asm!(
    ".section .text.entry",
    ".global _start",
    "_start:",
    "    la sp, boot_stack_top",
    "    la t0, _sbss",
    "    la t1, _ebss",
    "1:",
    "    bgeu t0, t1, 2f",
    "    sd zero, 0(t0)",
    "    addi t0, t0, 8",
    "    j 1b",
    "2:",
    "    call rust_main",
    "3:",
    "    wfi",
    "    j 3b",
    "",
    ".section .bss.stack",
    ".balign 16",
    ".global boot_stack",
    "boot_stack:",
    "    .space 4096 * 16",
    ".global boot_stack_top",
    "boot_stack_top:",
    ".balign 16",
    ".global ktrap_stack",
    "ktrap_stack:",
    "    .space 4096 * 4",
    ".global ktrap_stack_top",
    "ktrap_stack_top:",
);

#[no_mangle]
extern "C" fn rust_main() -> ! {
    uart::init();
    clint::init();
    csr::init_pmp_and_delegation();
    mm::init();
    proc::trap::init();
    fs::init(INIT_BINS);

    let mem = mm::mem_info();
    println!("\x1b[1;36m");
    println!("  ______    _        ____   _____       _____  _____  _____  _____ __      __");
    println!(" |  ____|  | |      / __ \\ / ____|     |  __ \\|_   _|/ ____|/ ____|\\ \\    / /");
    println!(" | |__   __| |_   _| |  | | (___ ______| |__) | | | | (___ | |      \\ \\  / / ");
    println!(" |  __| / _` | | | | |  | |\\___ \\______|  _  /  | |  \\___ \\| |       \\ \\/ /  ");
    println!(" | |___| (_| | |_| | |__| |____) |     | | \\ \\ _| |_ ____) | |____    \\  /   ");
    println!(" |______\\__,_|\\__, |\\____/|_____/      |_|  \\_\\_____|_____/ \\_____|    \\/    ");
    println!("               __/ |                                                         ");
    println!("              |___/   v0.1.0 | RISC-V 64-bit | Sv39 + RAMFS + ELF + Sem      \x1b[0m");
    println!(
        "[kernel] RAM: {} KiB frames free, {} KiB heap | RAMFS mounted ({} ELF binaries)",
        (mem.free_frames * 4096) / 1024,
        mem.heap_total / 1024,
        INIT_BINS.len()
    );
    println!("[kernel] Launching /bin/sh in U-mode (PID 1)...\n");

    let args = vec![String::from("/bin/sh")];
    proc::spawn_process("/bin/sh", &args, 0, "/", None, None)
        .expect("failed to load /bin/sh ELF from RAMFS");

    proc::scheduler::schedule();
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    println!("\n[KERNEL PANIC] {}", info);
    power::shutdown();
}
