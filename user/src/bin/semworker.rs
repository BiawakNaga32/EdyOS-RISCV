#![no_std]
#![no_main]

use core::fmt::Write;
use ulib::*;

entry!(main);

const COUNTER_PATH: &str = "/tmp/.sem_counter";
const QUEUE_PATH: &str = "/tmp/.sem_queue";

fn read_u64_file(path: &str) -> usize {
    let fd = open(path, O_RDONLY);
    if fd < 0 {
        return 0;
    }
    let mut buf = [0u8; 32];
    let n = read(fd as usize, &mut buf);
    close(fd as usize);
    if n <= 0 {
        return 0;
    }
    let s = core::str::from_utf8(&buf[..n as usize]).unwrap_or("0").trim();
    parse_usize(s).unwrap_or(0)
}

fn write_u64_file(path: &str, val: usize) {
    struct StrBuf {
        buf: [u8; 32],
        len: usize,
    }
    impl Write for StrBuf {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            for &b in s.as_bytes() {
                if self.len < self.buf.len() {
                    self.buf[self.len] = b;
                    self.len += 1;
                }
            }
            Ok(())
        }
    }
    let mut sb = StrBuf { buf: [0; 32], len: 0 };
    let _ = write!(&mut sb, "{}", val);
    let fd = open(path, O_WRONLY | O_CREAT | O_TRUNC);
    if fd >= 0 {
        write(fd as usize, &sb.buf[..sb.len]);
        close(fd as usize);
    }
}

fn queue_push(item: u8) -> usize {
    let mut buf = [0u8; 16];
    let mut len = 0usize;
    let rfd = open(QUEUE_PATH, O_RDONLY);
    if rfd >= 0 {
        let n = read(rfd as usize, &mut buf);
        close(rfd as usize);
        if n > 0 {
            len = n as usize;
        }
    }
    if len < buf.len() {
        buf[len] = item;
        len += 1;
    }
    let wfd = open(QUEUE_PATH, O_WRONLY | O_CREAT | O_TRUNC);
    if wfd >= 0 {
        write(wfd as usize, &buf[..len]);
        close(wfd as usize);
    }
    len
}

fn queue_pop() -> (u8, usize) {
    let mut buf = [0u8; 16];
    let mut len = 0usize;
    let rfd = open(QUEUE_PATH, O_RDONLY);
    if rfd >= 0 {
        let n = read(rfd as usize, &mut buf);
        close(rfd as usize);
        if n > 0 {
            len = n as usize;
        }
    }
    if len == 0 {
        return (0, 0);
    }
    let item = buf[0];
    let remaining = len - 1;
    let wfd = open(QUEUE_PATH, O_WRONLY | O_CREAT | O_TRUNC);
    if wfd >= 0 {
        if remaining > 0 {
            write(wfd as usize, &buf[1..len]);
        }
        close(wfd as usize);
    }
    (item, remaining)
}

fn main(args: &[&str]) -> i32 {
    if args.len() < 3 {
        eprintln!("usage: semworker <race|mutex|prod|cons> <iters>");
        return 1;
    }
    let mode = args[1];
    let iters = parse_usize(args[2]).unwrap_or(10);
    let pid = getpid();

    match mode {
        "race" => {
            for _ in 0..iters {
                let v = read_u64_file(COUNTER_PATH);
                yield_now();
                write_u64_file(COUNTER_PATH, v + 1);
            }
            0
        }
        "mutex" => {
            let sem = sem_open("sem_demo_mutex", 1);
            if sem < 0 {
                eprintln!("semworker: failed to open mutex semaphore");
                return 1;
            }
            for _ in 0..iters {
                sem_wait(sem as usize);
                let v = read_u64_file(COUNTER_PATH);
                yield_now();
                write_u64_file(COUNTER_PATH, v + 1);
                sem_post(sem as usize);
            }
            0
        }
        "prod" => {
            let empty = sem_open("pc_empty", 3);
            let full = sem_open("pc_full", 0);
            let mutex = sem_open("pc_mutex", 1);
            if empty < 0 || full < 0 || mutex < 0 {
                return 1;
            }
            for item in 1..=iters {
                sem_wait(empty as usize);
                sem_wait(mutex as usize);
                let qlen = queue_push(item as u8);
                println!("  [Producer pid={}] produced item #{} (buffer={}/3)", pid, item, qlen);
                sem_post(mutex as usize);
                sem_post(full as usize);
                sleep(10);
            }
            0
        }
        "cons" => {
            let empty = sem_open("pc_empty", 3);
            let full = sem_open("pc_full", 0);
            let mutex = sem_open("pc_mutex", 1);
            if empty < 0 || full < 0 || mutex < 0 {
                return 1;
            }
            for _ in 0..iters {
                sem_wait(full as usize);
                sem_wait(mutex as usize);
                let (item, qlen) = queue_pop();
                println!("  [Consumer pid={}] consumed item #{} (buffer={}/3)", pid, item, qlen);
                sem_post(mutex as usize);
                sem_post(empty as usize);
                sleep(30);
            }
            0
        }
        _ => {
            eprintln!("semworker: unknown mode '{}'", mode);
            1
        }
    }
}
