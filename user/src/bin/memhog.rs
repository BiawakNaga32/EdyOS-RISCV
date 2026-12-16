#![no_std]
#![no_main]

use ulib::*;

entry!(main);

fn main(args: &[&str]) -> i32 {
    if args.len() > 1 && args[1] == "child" {
        sleep(4000);
        return 0;
    }

    let mut before = MemInfo::default();
    meminfo(&mut before);
    println!("[memhog] before: free_frames = {}", before.free_frames);

    let mut pids = [0isize; 5];
    for i in 0..5 {
        let pid = spawn("/bin/memhog", &["memhog", "child"], -1, -1);
        println!("[memhog] spawn #{} -> pid {}", i, pid);
        pids[i] = pid;
    }

    sleep(500);

    let mut during = MemInfo::default();
    meminfo(&mut during);
    println!("[memhog] during: free_frames = {}", during.free_frames);
    println!(
        "[memhog] delta = {} frames ({} KiB)",
        before.free_frames as isize - during.free_frames as isize,
        (before.free_frames as isize - during.free_frames as isize) * 4
    );

    for &p in &pids {
        if p > 0 {
            waitpid(p);
        }
    }

    let mut after = MemInfo::default();
    meminfo(&mut after);
    println!("[memhog] after wait: free_frames = {}", after.free_frames);
    0
}