#![no_std]
#![no_main]

use core::arch::global_asm;
use core::panic::PanicInfo;
use core::ptr::write_volatile;

global_asm!(
    ".section .text.entry",
    ".global _start",
    "_start:",
    "    la sp, boot_stack_top",
    "    call rust_main",
    ".section .bss.stack",
    ".balign 16",
    ".global boot_stack",
    "boot_stack:",
    "    .space 4096 * 16",
    ".global boot_stack_top",
    "boot_stack_top:",
);

#[no_mangle]
extern "C" fn rust_main() -> ! {
    let uart = 0x1000_0000 as *mut u8;
    for &b in b"Hello from EdyOS-RISCV!\n" {
        unsafe { write_volatile(uart, b); }
    }
    loop {}
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {}
}