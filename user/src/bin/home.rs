#![no_std]
#![no_main]

use ulib::*;

entry!(main);

const BANNER: &str = "\
\x1b[1;36m\
  _____    _          ____   _____ \n\
 | ____|  | |        / __ \\ / ____|\n\
 |  _|    | |_   _  | |  | | (___  \n\
 | |___   | | | | | | |  | |\\___ \\ \n\
 |_____|  |_| |_| | | |__| |____) |\n\
         EdyOS-RISCV\n\
\x1b[0m";

fn main(_args: &[&str]) -> i32 {
    print!("\x1b[2J\x1b[3J\x1b[H");

    print!("{}", BANNER);

    println!("        \x1b[1;34mv0.1.0\x1b[0m | RISC-V 64-bit | Sv39 + RAMFS + ELF + Sem");

    let mut info = MemInfo::default();
    if meminfo(&mut info) == 0 {
        let free_kib = info.free_frames * 4;
        let heap_kib = info.heap_total / 1024;
        println!(
            "[kernel] RAM: {} KiB frames free, {} KiB heap | RAMFS mounted",
            free_kib, heap_kib
        );
    }

    println!();
    println!("Welcome to EdyOS-RISCV (Unix-like OS on RISC-V 64-bit)");
    println!("Type 'help', 'ls /bin', or 'run /apps/semtest' to get started.");
    println!();
    0
}