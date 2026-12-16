#![no_std]
#![no_main]

use ulib::*;

entry!(main);

fn count_files(dir: &str) -> usize {
    let mut entries = [DirEntry::default(); 64];
    let n = readdir(dir, &mut entries);
    if n <= 0 {
        return 0;
    }
    entries[..n as usize]
        .iter()
        .filter(|e| e.is_dir == 0)
        .count()
}

fn print_motd() {
    let fd = open("/etc/motd", O_RDONLY);
    if fd >= 0 {
        let mut buf = [0u8; 256];
        loop {
            let n = read(fd as usize, &mut buf);
            if n <= 0 {
                break;
            }
            write(STDOUT, &buf[..n as usize]);
        }
        close(fd as usize);
        println!();
    } else {
        println!("Welcome to EdyOS-RISCV (Unix-like OS on RISC-V 64-bit)");
        println!("Type 'help', 'ls /bin', or 'run /apps/semtest' to get started.");
        println!();
    }
}

fn main(_args: &[&str]) -> i32 {
    print!("\x1b[0m\x1b[2J\x1b[3J\x1b[H");

    println!("\x1b[1;36m");
    println!("  ______    _        ____   _____       _____  _____  _____  _____ __      __");
    println!(" |  ____|  | |      / __ \\ / ____|     |  __ \\|_   _|/ ____|/ ____|\\ \\    / /");
    println!(" | |__   __| |_   _| |  | | (___ ______| |__) | | | | (___ | |      \\ \\  / / ");
    println!(" |  __| / _` | | | | |  | |\\___ \\______|  _  /  | |  \\___ \\| |       \\ \\/ /  ");
    println!(" | |___| (_| | |_| | |__| |____) |     | | \\ \\ _| |_ ____) | |____    \\  /   ");
    println!(" |______\\__,_|\\__, |\\____/|_____/      |_|  \\_\\_____|_____/ \\_____|    \\/    ");
    println!("               __/ |                                                         ");
    println!("              |___/   v0.1.0 | RISC-V 64-bit | Sv39 + RAMFS + ELF + Sem      \x1b[0m");

    let mut info = MemInfo::default();
    if meminfo(&mut info) == 0 {
        let bin_count = count_files("/bin") + count_files("/apps");
        println!(
            "[kernel] RAM: {} KiB frames free, {} KiB heap | RAMFS mounted ({} ELF binaries)",
            (info.free_frames * 4096) / 1024,
            info.heap_total / 1024,
            bin_count
        );
    }

    println!();
    print_motd();
    0
}
