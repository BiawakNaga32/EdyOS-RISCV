pub mod scheduler;
pub mod trap;

use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::elf::load_elf;
use crate::fs::{pipe, ramfs};
use crate::mm::sv39::PageTable;
use crate::sync::cell::KernelCell;
use crate::sync::semaphore;

pub const MAX_PROCS: usize = 32;
pub const MAX_FDS: usize = 32;

#[repr(C)]
pub struct TrapFrame {
    pub regs: [u64; 32],
    pub epc: u64,
    pub satp: u64,
}

impl TrapFrame {
    pub fn zeroed() -> Self {
        Self {
            regs: [0; 32],
            epc: 0,
            satp: 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlockReason {
    Stdin,
    Sleep(u64),
    WaitPid(usize), // 0 = any child, >0 = specific child pid
    Semaphore(usize),
    PipeRead(usize),
    PipeWrite(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProcState {
    Ready,
    Running,
    Blocked(BlockReason),
    Zombie(i32),
}

impl ProcState {
    pub fn code(self) -> u32 {
        match self {
            ProcState::Ready => 0,
            ProcState::Running => 1,
            ProcState::Blocked(BlockReason::Stdin) => 2,
            ProcState::Blocked(BlockReason::Sleep(_)) => 3,
            ProcState::Blocked(BlockReason::WaitPid(_)) => 4,
            ProcState::Blocked(BlockReason::Semaphore(_)) => 5,
            ProcState::Blocked(BlockReason::PipeRead(_)) => 6,
            ProcState::Blocked(BlockReason::PipeWrite(_)) => 7,
            ProcState::Zombie(_) => 8,
        }
    }
}

#[derive(Clone)]
pub enum FdKind {
    Stdin,
    Stdout,
    Stderr,
    File {
        path: String,
        offset: usize,
        readable: bool,
        writable: bool,
        append: bool,
    },
    PipeRead(usize),
    PipeWrite(usize),
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UserProcInfo {
    pub pid: u32,
    pub ppid: u32,
    pub state: u32,
    pub _pad: u32,
    pub name: [u8; 32],
}

pub struct Process {
    pub pid: usize,
    pub ppid: usize,
    pub name: String,
    pub state: ProcState,
    pub cwd: String,
    pub page_table: Option<PageTable>,
    pub trapframe: Box<TrapFrame>,
    pub fds: [Option<FdKind>; MAX_FDS],
}

impl Process {
    pub fn tf_ptr(&mut self) -> *mut TrapFrame {
        &mut *self.trapframe as *mut TrapFrame
    }

    pub fn alloc_fd(&mut self, kind: FdKind) -> Option<usize> {
        for (i, slot) in self.fds.iter_mut().enumerate() {
            if slot.is_none() {
                *slot = Some(kind);
                return Some(i);
            }
        }
        None
    }

    pub fn close_fd(&mut self, fd: usize) -> Result<Option<(bool, usize)>, ()> {
        let slot = self.fds.get_mut(fd).ok_or(())?;
        let kind = slot.take().ok_or(())?;
        match kind {
            FdKind::PipeRead(id) => {
                pipe::close_read(id);
                Ok(Some((false, id))) // false = closed read end -> wake writers
            }
            FdKind::PipeWrite(id) => {
                pipe::close_write(id);
                Ok(Some((true, id))) // true = closed write end -> wake readers
            }
            _ => Ok(None),
        }
    }

    pub fn close_all_fds(&mut self) -> Vec<(bool, usize)> {
        let mut pipe_events = Vec::new();
        for i in 0..MAX_FDS {
            if let Ok(Some(ev)) = self.close_fd(i) {
                pipe_events.push(ev);
            }
        }
        pipe_events
    }
}

pub struct ProcTable {
    pub procs: [Option<Process>; MAX_PROCS],
    pub current: Option<usize>,
    pub last_scheduled: usize,
    pub next_pid: usize,
}

impl ProcTable {
    const fn new() -> Self {
        const NONE: Option<Process> = None;
        Self {
            procs: [NONE; MAX_PROCS],
            current: None,
            last_scheduled: MAX_PROCS - 1,
            next_pid: 1,
        }
    }
}

pub static PROC_TABLE: KernelCell<ProcTable> = KernelCell::new(ProcTable::new());

fn empty_fds() -> [Option<FdKind>; MAX_FDS] {
    const NONE: Option<FdKind> = None;
    [NONE; MAX_FDS]
}

fn clone_fd_for_child(kind: &FdKind) -> FdKind {
    match kind {
        FdKind::PipeRead(id) => {
            pipe::clone_read(*id);
            FdKind::PipeRead(*id)
        }
        FdKind::PipeWrite(id) => {
            pipe::clone_write(*id);
            FdKind::PipeWrite(*id)
        }
        other => other.clone(),
    }
}

/// Spawn a new U-mode process by loading an ELF64 executable from RAMFS.
pub fn spawn_process(
    abs_path: &str,
    args: &[String],
    ppid: usize,
    cwd: &str,
    stdin_override: Option<FdKind>,
    stdout_override: Option<FdKind>,
) -> Result<usize, &'static str> {
    let elf_bytes = ramfs::read_whole_file(abs_path).map_err(|_| "executable not found")?;
    let loaded = load_elf(&elf_bytes, args)?;

    let table = PROC_TABLE.get_mut();
    let slot = table
        .procs
        .iter()
        .position(|p| p.is_none())
        .ok_or("process table full")?;

    let pid = table.next_pid;
    table.next_pid += 1;

    let mut tf = Box::new(TrapFrame::zeroed());
    tf.epc = loaded.entry;
    tf.satp = loaded.page_table.satp();
    tf.regs[2] = loaded.user_sp; // sp
    tf.regs[10] = loaded.argc;   // a0
    tf.regs[11] = loaded.argv;   // a1

    let mut fds = empty_fds();
    fds[0] = Some(stdin_override.unwrap_or(FdKind::Stdin));
    fds[1] = Some(stdout_override.unwrap_or(FdKind::Stdout));
    fds[2] = Some(FdKind::Stderr);

    let name = abs_path
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(abs_path)
        .to_string();

    table.procs[slot] = Some(Process {
        pid,
        ppid,
        name,
        state: ProcState::Ready,
        cwd: cwd.to_string(),
        page_table: Some(loaded.page_table),
        trapframe: tf,
        fds,
    });

    Ok(pid)
}

/// Spawn a child from the current running process, optionally redirecting stdin/stdout FDs.
pub fn spawn_from_current(
    abs_path: &str,
    args: &[String],
    stdin_fd: isize,
    stdout_fd: isize,
) -> Result<usize, &'static str> {
    let (ppid, cwd, stdin_kind, stdout_kind) = {
        let table = PROC_TABLE.get();
        let cur_slot = table.current.ok_or("no current process")?;
        let cur = table.procs[cur_slot].as_ref().ok_or("invalid current process")?;

        let stdin_k = if stdin_fd >= 0 {
            let k = cur
                .fds
                .get(stdin_fd as usize)
                .and_then(|f| f.as_ref())
                .ok_or("invalid stdin fd")?;
            Some(clone_fd_for_child(k))
        } else {
            cur.fds[0].as_ref().map(clone_fd_for_child)
        };

        let stdout_k = if stdout_fd >= 0 {
            let k = cur
                .fds
                .get(stdout_fd as usize)
                .and_then(|f| f.as_ref())
                .ok_or("invalid stdout fd")?;
            Some(clone_fd_for_child(k))
        } else {
            cur.fds[1].as_ref().map(clone_fd_for_child)
        };

        (cur.pid, cur.cwd.clone(), stdin_k, stdout_k)
    };

    match spawn_process(abs_path, args, ppid, &cwd, stdin_kind.clone(), stdout_kind.clone()) {
        Ok(pid) => Ok(pid),
        Err(e) => {
            // Release cloned pipe refcounts on spawn failure
            if let Some(FdKind::PipeRead(id)) = stdin_kind {
                pipe::close_read(id);
            }
            if let Some(FdKind::PipeWrite(id)) = stdout_kind {
                pipe::close_write(id);
            }
            Err(e)
        }
    }
}

pub fn wake_pipe_readers(pipe_id: usize) {
    let table = PROC_TABLE.get_mut();
    for p in table.procs.iter_mut().flatten() {
        if p.state == ProcState::Blocked(BlockReason::PipeRead(pipe_id)) {
            p.state = ProcState::Ready;
        }
    }
}

pub fn wake_pipe_writers(pipe_id: usize) {
    let table = PROC_TABLE.get_mut();
    for p in table.procs.iter_mut().flatten() {
        if p.state == ProcState::Blocked(BlockReason::PipeWrite(pipe_id)) {
            p.state = ProcState::Ready;
        }
    }
}

pub fn wake_pid(target_pid: usize) {
    let table = PROC_TABLE.get_mut();
    for p in table.procs.iter_mut().flatten() {
        if p.pid == target_pid && matches!(p.state, ProcState::Blocked(_)) {
            p.state = ProcState::Ready;
            return;
        }
    }
}

fn handle_pipe_close_events(events: Vec<(bool, usize)>) {
    for (closed_write, pipe_id) in events {
        if closed_write {
            wake_pipe_readers(pipe_id);
        } else {
            wake_pipe_writers(pipe_id);
        }
    }
}

/// Terminate a process (by slot index) with `exit_code`.
pub fn terminate_slot(slot: usize, exit_code: i32) {
    let (pid, ppid, pipe_events) = {
        let table = PROC_TABLE.get_mut();
        let Some(p) = table.procs[slot].as_mut() else {
            return;
        };
        let pid = p.pid;
        let ppid = p.ppid;
        p.page_table = None; // immediately free all user frames & page tables
        let events = p.close_all_fds();
        p.state = ProcState::Zombie(exit_code);
        (pid, ppid, events)
    };

    semaphore::remove_waiter(pid);
    handle_pipe_close_events(pipe_events);

    let table = PROC_TABLE.get_mut();

    // Reparent children to PID 1 (init) and reap any zombie children whose parent just exited
    for i in 0..MAX_PROCS {
        if let Some(child) = table.procs[i].as_mut() {
            if child.ppid == pid {
                if matches!(child.state, ProcState::Zombie(_)) {
                    table.procs[i] = None;
                } else {
                    child.ppid = 1;
                }
            }
        }
    }

    // If PID 1 (init shell) exited, clear slot so scheduler halts cleanly
    if pid == 1 {
        table.procs[slot] = None;
        return;
    }

    // Check if parent exists; if parent is waiting on us, wake it. If parent is gone, auto-reap.
    let mut parent_alive = false;
    for p in table.procs.iter_mut().flatten() {
        if p.pid == ppid && !matches!(p.state, ProcState::Zombie(_)) {
            parent_alive = true;
            if p.state == ProcState::Blocked(BlockReason::WaitPid(pid))
                || p.state == ProcState::Blocked(BlockReason::WaitPid(0))
            {
                p.state = ProcState::Ready;
            }
        }
    }
    if !parent_alive {
        table.procs[slot] = None;
    }
}

pub fn kill_pid(target_pid: usize) -> Result<(), ()> {
    if target_pid <= 1 {
        return Err(()); // refuse to kill init (PID 1) via kill
    }
    let slot = {
        let table = PROC_TABLE.get();
        table
            .procs
            .iter()
            .position(|p| matches!(p, Some(proc) if proc.pid == target_pid && !matches!(proc.state, ProcState::Zombie(_))))
    };
    let Some(slot) = slot else {
        return Err(());
    };
    terminate_slot(slot, -9);
    Ok(())
}

/// Try to reap a zombie child of `parent_pid`.
/// `target_pid == 0` matches any child; `target_pid > 0` matches that exact child.
/// Returns `Ok(Some((child_pid, exit_code)))` if reaped, `Ok(None)` if matching child exists but still alive,
/// or `Err(())` if no such child exists.
pub fn try_reap_child(parent_pid: usize, target_pid: usize) -> Result<Option<(usize, i32)>, ()> {
    let table = PROC_TABLE.get_mut();
    let mut found_alive = false;
    for i in 0..MAX_PROCS {
        if let Some(child) = table.procs[i].as_ref() {
            if child.ppid == parent_pid && (target_pid == 0 || child.pid == target_pid) {
                if let ProcState::Zombie(code) = child.state {
                    let cpid = child.pid;
                    table.procs[i] = None;
                    return Ok(Some((cpid, code)));
                } else {
                    found_alive = true;
                }
            }
        }
    }
    if found_alive {
        Ok(None)
    } else {
        Err(())
    }
}

pub fn list_procs() -> Vec<UserProcInfo> {
    let table = PROC_TABLE.get();
    let mut out = Vec::new();
    for p in table.procs.iter().flatten() {
        let mut name_buf = [0u8; 32];
        let bytes = p.name.as_bytes();
        let n = bytes.len().min(31);
        name_buf[..n].copy_from_slice(&bytes[..n]);
        out.push(UserProcInfo {
            pid: p.pid as u32,
            ppid: p.ppid as u32,
            state: p.state.code(),
            _pad: 0,
            name: name_buf,
        });
    }
    out
}
