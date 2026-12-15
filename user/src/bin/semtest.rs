#![no_std]
#![no_main]

use ulib::*;

entry!(main);

const COUNTER_PATH: &str = "/tmp/.sem_counter";
const QUEUE_PATH: &str = "/tmp/.sem_queue";

fn reset_counter() {
    let fd = open(COUNTER_PATH, O_WRONLY | O_CREAT | O_TRUNC);
    if fd >= 0 {
        write(fd as usize, b"0");
        close(fd as usize);
    }
}

fn read_counter() -> usize {
    let fd = open(COUNTER_PATH, O_RDONLY);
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

fn run_race_demo() {
    println!("\x1b[1;33m[1] Race Condition Demo (3 processes x 10 increments, NO Semaphore)\x1b[0m");
    reset_counter();
    let mut pids = [0isize; 3];
    for p in &mut pids {
        *p = spawn("/apps/semworker", &["semworker", "race", "10"], -1, -1);
    }
    for &p in &pids {
        if p > 0 {
            waitpid(p);
        }
    }
    let val = read_counter();
    println!(
        "  Result: counter = {} (expected 30) -> {}",
        val,
        if val < 30 {
            "\x1b[1;31mLOST UPDATES / DATA RACE!\x1b[0m"
        } else {
            "lucky interleaving"
        }
    );
    let _ = unlink(COUNTER_PATH, false);
}

fn run_mutex_demo() {
    println!("\x1b[1;32m[2] Binary Semaphore Mutex Demo (3 processes x 10 increments, WITH Semaphore)\x1b[0m");
    reset_counter();
    let _ = sem_unlink("sem_demo_mutex");
    let sem = sem_open("sem_demo_mutex", 1);
    if sem < 0 {
        eprintln!("  semtest: failed to create semaphore");
        return;
    }
    let mut pids = [0isize; 3];
    for p in &mut pids {
        *p = spawn("/apps/semworker", &["semworker", "mutex", "10"], -1, -1);
    }
    for &p in &pids {
        if p > 0 {
            waitpid(p);
        }
    }
    let val = read_counter();
    let mut waiters = 0u64;
    let sem_val = sem_getval(sem as usize, Some(&mut waiters));
    println!(
        "  Result: counter = {}/30, sem_val={}, waiters={} -> {}",
        val,
        sem_val,
        waiters,
        if val == 30 {
            "\x1b[1;32mPASS (Mutual Exclusion Verified!)\x1b[0m"
        } else {
            "\x1b[1;31mFAIL\x1b[0m"
        }
    );
    let _ = sem_unlink("sem_demo_mutex");
    let _ = unlink(COUNTER_PATH, false);
}

fn run_prodcons_demo() {
    println!("\x1b[1;36m[3] Producer-Consumer Demo (Bounded Buffer=3, Counting Semaphores empty/full/mutex)\x1b[0m");
    let fd = open(QUEUE_PATH, O_WRONLY | O_CREAT | O_TRUNC);
    if fd >= 0 {
        close(fd as usize);
    }
    let _ = sem_unlink("pc_empty");
    let _ = sem_unlink("pc_full");
    let _ = sem_unlink("pc_mutex");
    let empty = sem_open("pc_empty", 3);
    let full = sem_open("pc_full", 0);
    let mutex = sem_open("pc_mutex", 1);
    if empty < 0 || full < 0 || mutex < 0 {
        eprintln!("  semtest: failed to create producer-consumer semaphores");
        return;
    }

    let prod = spawn("/apps/semworker", &["semworker", "prod", "6"], -1, -1);
    let cons = spawn("/apps/semworker", &["semworker", "cons", "6"], -1, -1);
    if prod > 0 {
        waitpid(prod);
    }
    if cons > 0 {
        waitpid(cons);
    }

    let e_val = sem_getval(empty as usize, None);
    let f_val = sem_getval(full as usize, None);
    let m_val = sem_getval(mutex as usize, None);
    println!(
        "  Final semaphores: empty={} (exp 3), full={} (exp 0), mutex={} (exp 1) -> {}",
        e_val,
        f_val,
        m_val,
        if e_val == 3 && f_val == 0 && m_val == 1 {
            "\x1b[1;32mPASS (Synchronization Verified!)\x1b[0m"
        } else {
            "\x1b[1;31mFAIL\x1b[0m"
        }
    );

    let _ = sem_unlink("pc_empty");
    let _ = sem_unlink("pc_full");
    let _ = sem_unlink("pc_mutex");
    let _ = unlink(QUEUE_PATH, false);
}

fn main(args: &[&str]) -> i32 {
    let mode = if args.len() > 1 { args[1] } else { "all" };
    match mode {
        "race" => run_race_demo(),
        "mutex" => run_mutex_demo(),
        "prodcons" => run_prodcons_demo(),
        "all" => {
            run_race_demo();
            println!();
            run_mutex_demo();
            println!();
            run_prodcons_demo();
        }
        _ => {
            eprintln!("usage: semtest [race | mutex | prodcons | all]");
            return 1;
        }
    }
    0
}
