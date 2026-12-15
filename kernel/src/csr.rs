#![allow(dead_code)]

use core::arch::asm;

pub const MSTATUS_MIE: u64 = 1 << 3;
pub const MSTATUS_MPIE: u64 = 1 << 7;
pub const MSTATUS_MPP_MASK: u64 = 3 << 11;
pub const MSTATUS_MPP_USER: u64 = 0 << 11;
pub const MSTATUS_FS_INITIAL: u64 = 1 << 13;

pub const MIE_MTIE: u64 = 1 << 7;

pub const SATP_MODE_SV39: u64 = 8 << 60;

#[inline]
pub fn read_mstatus() -> u64 {
    let val: u64;
    unsafe { asm!("csrr {}, mstatus", out(reg) val) };
    val
}

#[inline]
pub fn write_mstatus(val: u64) {
    unsafe { asm!("csrw mstatus, {}", in(reg) val) };
}

#[inline]
pub fn write_mtvec(val: u64) {
    unsafe { asm!("csrw mtvec, {}", in(reg) val) };
}

#[inline]
pub fn read_mepc() -> u64 {
    let val: u64;
    unsafe { asm!("csrr {}, mepc", out(reg) val) };
    val
}

#[inline]
pub fn write_mepc(val: u64) {
    unsafe { asm!("csrw mepc, {}", in(reg) val) };
}

#[inline]
pub fn read_mcause() -> u64 {
    let val: u64;
    unsafe { asm!("csrr {}, mcause", out(reg) val) };
    val
}

#[inline]
pub fn read_mtval() -> u64 {
    let val: u64;
    unsafe { asm!("csrr {}, mtval", out(reg) val) };
    val
}

#[inline]
pub fn write_mie(val: u64) {
    unsafe { asm!("csrw mie, {}", in(reg) val) };
}

#[inline]
pub fn read_mie() -> u64 {
    let val: u64;
    unsafe { asm!("csrr {}, mie", out(reg) val) };
    val
}

#[inline]
pub fn write_mscratch(val: u64) {
    unsafe { asm!("csrw mscratch, {}", in(reg) val) };
}

#[inline]
pub fn write_satp(val: u64) {
    unsafe {
        asm!("csrw satp, {}", in(reg) val);
        asm!("sfence.vma zero, zero");
    }
}

#[inline]
pub fn read_mhartid() -> u64 {
    let val: u64;
    unsafe { asm!("csrr {}, mhartid", out(reg) val) };
    val
}

#[inline]
pub fn read_misa() -> u64 {
    let val: u64;
    unsafe { asm!("csrr {}, misa", out(reg) val) };
    val
}

#[inline]
pub fn read_marchid() -> u64 {
    let val: u64;
    unsafe { asm!("csrr {}, marchid", out(reg) val) };
    val
}

/// Configure PMP entry 0 as TOR covering all 56-bit physical memory with R/W/X
/// so U-mode accesses allowed by Sv39 page tables pass PMP checks.
pub fn init_pmp_and_delegation() {
    unsafe {
        // Keep all exceptions & interrupts handled in M-mode kernel
        asm!("csrw medeleg, zero");
        asm!("csrw mideleg, zero");

        // PMP0 TOR covering [0, 0x00ff_ffff_ffff_fffc) with R|W|X
        let pmpaddr0: u64 = 0x003f_ffff_ffff_ffff;
        let pmpcfg0: u64 = 0x0f; // R=1, W=1, X=1, A=01 (TOR)
        asm!("csrw pmpaddr0, {}", in(reg) pmpaddr0);
        asm!("csrw pmpcfg0, {}", in(reg) pmpcfg0);
    }
}
