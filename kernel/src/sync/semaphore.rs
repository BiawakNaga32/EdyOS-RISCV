use alloc::collections::VecDeque;
use alloc::string::String;

use crate::sync::cell::KernelCell;

const MAX_SEMS: usize = 32;

struct Semaphore {
    name: String,
    count: usize,
    waiters: VecDeque<usize>, // FIFO queue of blocked PIDs
}

struct SemTable {
    slots: [Option<Semaphore>; MAX_SEMS],
}

impl SemTable {
    const fn new() -> Self {
        const NONE: Option<Semaphore> = None;
        Self {
            slots: [NONE; MAX_SEMS],
        }
    }
}

static SEMS: KernelCell<SemTable> = KernelCell::new(SemTable::new());

/// Open an existing named semaphore or create a new one with `init_val`.
pub fn open(name: &str, init_val: usize) -> Option<usize> {
    let table = SEMS.get_mut();
    for (id, slot) in table.slots.iter().enumerate() {
        if let Some(sem) = slot {
            if sem.name == name {
                return Some(id);
            }
        }
    }
    for (id, slot) in table.slots.iter_mut().enumerate() {
        if slot.is_none() {
            *slot = Some(Semaphore {
                name: String::from(name),
                count: init_val,
                waiters: VecDeque::new(),
            });
            return Some(id);
        }
    }
    None
}

/// Try to decrement the semaphore (P / wait).
/// Returns `Ok(true)` if acquired immediately, `Ok(false)` if `pid` was queued to block,
/// or `Err(())` if `sem_id` is invalid.
pub fn wait(sem_id: usize, pid: usize) -> Result<bool, ()> {
    let table = SEMS.get_mut();
    let sem = table.slots.get_mut(sem_id).and_then(|s| s.as_mut()).ok_or(())?;
    if sem.count > 0 {
        sem.count -= 1;
        Ok(true)
    } else {
        sem.waiters.push_back(pid);
        Ok(false)
    }
}

/// Increment the semaphore (V / post).
/// If a process is waiting, pops the oldest FIFO waiter and returns `Ok(Some(woken_pid))`
/// (transferring ownership directly to prevent starvation). Otherwise increments `count` and returns `Ok(None)`.
pub fn post(sem_id: usize) -> Result<Option<usize>, ()> {
    let table = SEMS.get_mut();
    let sem = table.slots.get_mut(sem_id).and_then(|s| s.as_mut()).ok_or(())?;
    if let Some(next_pid) = sem.waiters.pop_front() {
        Ok(Some(next_pid))
    } else {
        sem.count += 1;
        Ok(None)
    }
}

/// Return `(count, waiting_count)` for a semaphore.
pub fn get_value(sem_id: usize) -> Option<(usize, usize)> {
    let table = SEMS.get();
    let sem = table.slots.get(sem_id).and_then(|s| s.as_ref())?;
    Some((sem.count, sem.waiters.len()))
}

/// Remove a named semaphore from the table (returning any blocked PIDs so they can be woken/cleaned).
pub fn unlink(name: &str) -> Result<VecDeque<usize>, ()> {
    let table = SEMS.get_mut();
    for slot in table.slots.iter_mut() {
        if let Some(sem) = slot {
            if sem.name == name {
                let waiters = core::mem::take(&mut sem.waiters);
                *slot = None;
                return Ok(waiters);
            }
        }
    }
    Err(())
}

/// Remove a terminated/killed PID from all semaphore wait queues.
pub fn remove_waiter(pid: usize) {
    let table = SEMS.get_mut();
    for slot in table.slots.iter_mut().flatten() {
        slot.waiters.retain(|&p| p != pid);
    }
}
