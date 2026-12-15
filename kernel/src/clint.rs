use core::ptr::{read_volatile, write_volatile};

const CLINT_MTIME: usize = 0x0200_BFF8;
const CLINT_MTIMECMP0: usize = 0x0200_4000;

/// QEMU virt CLINT timebase frequency is 10 MHz (10,000 ticks per millisecond).
pub const TICKS_PER_MS: u64 = 10_000;
/// Preemption / polling tick interval: 10 ms.
pub const TIMER_INTERVAL: u64 = 10 * TICKS_PER_MS;

static mut BOOT_TIME: u64 = 0;

#[inline]
pub fn mtime() -> u64 {
    unsafe { read_volatile(CLINT_MTIME as *const u64) }
}

#[inline]
pub fn set_mtimecmp(val: u64) {
    unsafe { write_volatile(CLINT_MTIMECMP0 as *mut u64, val) };
}

pub fn init() {
    unsafe {
        BOOT_TIME = mtime();
    }
    schedule_next_tick();
}

pub fn schedule_next_tick() {
    set_mtimecmp(mtime().wrapping_add(TIMER_INTERVAL));
}

pub fn uptime_ms() -> u64 {
    let start = unsafe { BOOT_TIME };
    mtime().saturating_sub(start) / TICKS_PER_MS
}
