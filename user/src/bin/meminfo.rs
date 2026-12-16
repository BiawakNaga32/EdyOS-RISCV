#![no_std]
#![no_main]

use ulib::*;

entry!(main);

fn main(_args: &[&str]) -> i32 {
    let mut info = MemInfo::default();
    let ret = meminfo(&mut info);
    if ret < 0 {
        eprintln!("meminfo: syscall failed ({})", ret);
        return 1;
    }

    let used_frames = info.total_frames.saturating_sub(info.free_frames);
    let frame_kib = 4u64; // 1 frame = 4 KiB

    println!("=== EdyOS Memory Info ===");
    println!(
        "Physical frames : {} total | {} free | {} used ({} KiB used)",
        info.total_frames,
        info.free_frames,
        used_frames,
        used_frames * frame_kib
    );
    println!(
        "Kernel heap     : {} KiB total | {} KiB used",
        info.heap_total / 1024,
        info.heap_used / 1024
    );
    0
}