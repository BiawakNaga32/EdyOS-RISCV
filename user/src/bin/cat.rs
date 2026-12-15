#![no_std]
#![no_main]

use ulib::*;

entry!(main);

fn dump_fd(fd: usize) {
    let mut buf = [0u8; 512];
    loop {
        let n = read(fd, &mut buf);
        if n <= 0 {
            break;
        }
        write(STDOUT, &buf[..n as usize]);
    }
}

fn main(args: &[&str]) -> i32 {
    if args.len() <= 1 {
        dump_fd(STDIN);
        return 0;
    }

    let mut status = 0;
    for &path in &args[1..] {
        if path == "-" {
            dump_fd(STDIN);
            continue;
        }
        let fd = open(path, O_RDONLY);
        if fd < 0 {
            eprintln!("cat: {}: no such file or directory", path);
            status = 1;
            continue;
        }
        dump_fd(fd as usize);
        close(fd as usize);
    }
    status
}
