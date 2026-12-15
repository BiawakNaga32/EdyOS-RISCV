use core::ptr::write_volatile;

const SIFIVE_TEST_ADDR: usize = 0x0010_0000;
const FINISHER_PASS: u32 = 0x5555;
const FINISHER_RESET: u32 = 0x7777;

pub fn shutdown() -> ! {
    crate::println!("\n[EdyOS] System halting cleanly...");
    unsafe {
        write_volatile(SIFIVE_TEST_ADDR as *mut u32, FINISHER_PASS);
    }
    loop {
        unsafe { core::arch::asm!("wfi") };
    }
}

pub fn reboot() -> ! {
    crate::println!("\n[EdyOS] Rebooting...");
    unsafe {
        write_volatile(SIFIVE_TEST_ADDR as *mut u32, FINISHER_RESET);
    }
    loop {
        unsafe { core::arch::asm!("wfi") };
    }
}
