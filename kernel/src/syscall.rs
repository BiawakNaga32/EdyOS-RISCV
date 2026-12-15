use alloc::string::String;
use alloc::vec::Vec;

use crate::clint;
use crate::fs::pipe::{self, PipeRead, PipeWrite};
use crate::fs::ramfs;
use crate::mm;
use crate::power;
use crate::proc::{
    kill_pid, list_procs, spawn_from_current, terminate_slot, try_reap_child, wake_pid,
    wake_pipe_readers, wake_pipe_writers, BlockReason, FdKind, ProcState, UserProcInfo,
    PROC_TABLE,
};
use crate::sync::semaphore;
use crate::uart;

pub const SYS_READ: usize = 0;
pub const SYS_WRITE: usize = 1;
pub const SYS_OPEN: usize = 2;
pub const SYS_CLOSE: usize = 3;
pub const SYS_STAT: usize = 4;
pub const SYS_READDIR: usize = 5;
pub const SYS_MKDIR: usize = 6;
pub const SYS_UNLINK: usize = 7;
pub const SYS_RENAME: usize = 8;
pub const SYS_CHDIR: usize = 9;
pub const SYS_GETCWD: usize = 10;
pub const SYS_PIPE: usize = 11;
pub const SYS_SPAWN: usize = 12;
pub const SYS_WAITPID: usize = 13;
pub const SYS_EXIT: usize = 14;
pub const SYS_YIELD: usize = 15;
pub const SYS_SLEEP: usize = 16;
pub const SYS_GETPID: usize = 17;
pub const SYS_KILL: usize = 18;
pub const SYS_PS: usize = 19;
pub const SYS_UPTIME: usize = 20;
pub const SYS_MEMINFO: usize = 21;
pub const SYS_SEM_OPEN: usize = 22;
pub const SYS_SEM_WAIT: usize = 23;
pub const SYS_SEM_POST: usize = 24;
pub const SYS_SEM_GETVAL: usize = 25;
pub const SYS_SEM_UNLINK: usize = 26;
pub const SYS_POWER: usize = 27;

const O_RDONLY: usize = 0;
const O_WRONLY: usize = 1;
const O_RDWR: usize = 2;
const O_CREAT: usize = 4;
const O_TRUNC: usize = 8;
const O_APPEND: usize = 16;

const EBADF: isize = -9;
const EAGAIN: isize = -11;
const ENOMEM: isize = -12;
const EFAULT: isize = -14;
const EINVAL: isize = -22;
const EMFILE: isize = -24;
const EPIPE: isize = -32;
const ENOSYS: isize = -38;
const ECHILD: isize = -10;
const ESRCH: isize = -3;

#[repr(C)]
#[derive(Clone, Copy)]
struct UserDirEntry {
    is_dir: u8,
    name_len: u8,
    _pad: u16,
    size: u64,
    name: [u8; 52],
}

enum SyscallOutcome {
    Return(isize),
    /// Block without advancing epc so syscall re-executes when woken.
    BlockRetry(BlockReason),
    /// Advance epc, store return value in a0, then block (used by sleep & semaphore wait).
    BlockAdvance(BlockReason, isize),
    /// Advance epc, store return value, and mark Ready to yield CPU.
    YieldReturn(isize),
    /// Current process terminated; nothing to restore.
    Exited,
}

fn read_user_path(slot: usize, ptr: usize, len: usize) -> Result<String, isize> {
    let table = PROC_TABLE.get();
    let p = table.procs[slot].as_ref().ok_or(EINVAL)?;
    let pt = p.page_table.as_ref().ok_or(EFAULT)?;
    let raw = pt.read_user_string(ptr, len).map_err(|_| EFAULT)?;
    Ok(ramfs::normalize_path(&p.cwd, &raw))
}

fn copy_from_cur_user(slot: usize, va: usize, dst: &mut [u8]) -> Result<(), isize> {
    let table = PROC_TABLE.get();
    let p = table.procs[slot].as_ref().ok_or(EINVAL)?;
    let pt = p.page_table.as_ref().ok_or(EFAULT)?;
    pt.copy_from_user(va, dst).map_err(|_| EFAULT)
}

fn copy_to_cur_user(slot: usize, va: usize, src: &[u8]) -> Result<(), isize> {
    let table = PROC_TABLE.get();
    let p = table.procs[slot].as_ref().ok_or(EINVAL)?;
    let pt = p.page_table.as_ref().ok_or(EFAULT)?;
    pt.copy_to_user(va, src).map_err(|_| EFAULT)
}

pub fn handle_syscall() {
    let (slot, sys_id, a0, a1, a2, a3, a4, a5) = {
        let table = PROC_TABLE.get();
        let slot = table.current.expect("syscall without current proc");
        let tf = &table.procs[slot].as_ref().unwrap().trapframe;
        (
            slot,
            tf.regs[17] as usize,
            tf.regs[10] as usize,
            tf.regs[11] as usize,
            tf.regs[12] as usize,
            tf.regs[13] as usize,
            tf.regs[14] as usize,
            tf.regs[15] as usize,
        )
    };

    let outcome = match sys_id {
        SYS_READ => sys_read(slot, a0, a1, a2),
        SYS_WRITE => sys_write(slot, a0, a1, a2),
        SYS_OPEN => sys_open(slot, a0, a1, a2),
        SYS_CLOSE => sys_close(slot, a0),
        SYS_STAT => sys_stat(slot, a0, a1, a2),
        SYS_READDIR => sys_readdir(slot, a0, a1, a2, a3),
        SYS_MKDIR => sys_mkdir(slot, a0, a1),
        SYS_UNLINK => sys_unlink(slot, a0, a1, a2 != 0),
        SYS_RENAME => sys_rename(slot, a0, a1, a2, a3),
        SYS_CHDIR => sys_chdir(slot, a0, a1),
        SYS_GETCWD => sys_getcwd(slot, a0, a1),
        SYS_PIPE => sys_pipe(slot, a0),
        SYS_SPAWN => sys_spawn(slot, a0, a1, a2, a3, a4 as isize, a5 as isize),
        SYS_WAITPID => sys_waitpid(slot, a0 as isize),
        SYS_EXIT => {
            terminate_slot(slot, a0 as i32);
            SyscallOutcome::Exited
        }
        SYS_YIELD => SyscallOutcome::YieldReturn(0),
        SYS_SLEEP => {
            let wake_ms = clint::uptime_ms().saturating_add(a0 as u64);
            SyscallOutcome::BlockAdvance(BlockReason::Sleep(wake_ms), 0)
        }
        SYS_GETPID => {
            let pid = PROC_TABLE.get().procs[slot].as_ref().unwrap().pid;
            SyscallOutcome::Return(pid as isize)
        }
        SYS_KILL => match kill_pid(a0) {
            Ok(()) => SyscallOutcome::Return(0),
            Err(()) => SyscallOutcome::Return(ESRCH),
        },
        SYS_PS => sys_ps(slot, a0, a1),
        SYS_UPTIME => SyscallOutcome::Return(clint::uptime_ms() as isize),
        SYS_MEMINFO => sys_meminfo(slot, a0),
        SYS_SEM_OPEN => sys_sem_open(slot, a0, a1, a2),
        SYS_SEM_WAIT => sys_sem_wait(slot, a0),
        SYS_SEM_POST => sys_sem_post(a0),
        SYS_SEM_GETVAL => sys_sem_getval(slot, a0, a1),
        SYS_SEM_UNLINK => sys_sem_unlink(slot, a0, a1),
        SYS_POWER => {
            if a0 == 1 {
                power::reboot();
            } else {
                power::shutdown();
            }
        }
        _ => SyscallOutcome::Return(ENOSYS),
    };

    let table = PROC_TABLE.get_mut();
    match outcome {
        SyscallOutcome::Return(ret) => {
            if let Some(p) = table.procs[slot].as_mut() {
                p.trapframe.epc += 4;
                p.trapframe.regs[10] = ret as u64;
                // Keep running same process immediately (or Ready -> next turn if desired)
                p.state = ProcState::Ready;
            }
        }
        SyscallOutcome::YieldReturn(ret) => {
            if let Some(p) = table.procs[slot].as_mut() {
                p.trapframe.epc += 4;
                p.trapframe.regs[10] = ret as u64;
                p.state = ProcState::Ready;
            }
        }
        SyscallOutcome::BlockRetry(reason) => {
            if let Some(p) = table.procs[slot].as_mut() {
                p.state = ProcState::Blocked(reason);
            }
        }
        SyscallOutcome::BlockAdvance(reason, ret) => {
            if let Some(p) = table.procs[slot].as_mut() {
                p.trapframe.epc += 4;
                p.trapframe.regs[10] = ret as u64;
                p.state = ProcState::Blocked(reason);
            }
        }
        SyscallOutcome::Exited => {}
    }
}

fn sys_read(slot: usize, fd: usize, buf_va: usize, len: usize) -> SyscallOutcome {
    if len == 0 {
        return SyscallOutcome::Return(0);
    }
    let kind = {
        let table = PROC_TABLE.get();
        let Some(p) = table.procs[slot].as_ref() else {
            return SyscallOutcome::Return(EINVAL);
        };
        match p.fds.get(fd).and_then(|f| f.as_ref()) {
            Some(k) => k.clone(),
            None => return SyscallOutcome::Return(EBADF),
        }
    };

    let capped = len.min(4096);
    match kind {
        FdKind::Stdin => {
            let mut kbuf = [0u8; 256];
            let max_n = capped.min(kbuf.len());
            let mut count = 0;
            while count < max_n {
                if let Some(b) = uart::pop_rx() {
                    kbuf[count] = b;
                    count += 1;
                } else {
                    break;
                }
            }
            if count == 0 {
                return SyscallOutcome::BlockRetry(BlockReason::Stdin);
            }
            match copy_to_cur_user(slot, buf_va, &kbuf[..count]) {
                Ok(()) => SyscallOutcome::Return(count as isize),
                Err(e) => SyscallOutcome::Return(e),
            }
        }
        FdKind::File {
            path,
            offset,
            readable,
            ..
        } => {
            if !readable {
                return SyscallOutcome::Return(EBADF);
            }
            let mut kbuf = Vec::with_capacity(capped);
            kbuf.resize(capped, 0);
            match ramfs::read_at(&path, offset, &mut kbuf) {
                Ok(n) => {
                    if let Err(e) = copy_to_cur_user(slot, buf_va, &kbuf[..n]) {
                        return SyscallOutcome::Return(e);
                    }
                    if let Some(Some(FdKind::File { offset: off, .. })) = PROC_TABLE
                        .get_mut()
                        .procs[slot]
                        .as_mut()
                        .and_then(|p| p.fds.get_mut(fd))
                    {
                        *off += n;
                    }
                    SyscallOutcome::Return(n as isize)
                }
                Err(e) => SyscallOutcome::Return(e.errno()),
            }
        }
        FdKind::PipeRead(pipe_id) => {
            let mut kbuf = Vec::with_capacity(capped);
            kbuf.resize(capped, 0);
            match pipe::read(pipe_id, &mut kbuf) {
                PipeRead::Data(n) => {
                    wake_pipe_writers(pipe_id);
                    match copy_to_cur_user(slot, buf_va, &kbuf[..n]) {
                        Ok(()) => SyscallOutcome::Return(n as isize),
                        Err(e) => SyscallOutcome::Return(e),
                    }
                }
                PipeRead::Eof => SyscallOutcome::Return(0),
                PipeRead::WouldBlock => SyscallOutcome::BlockRetry(BlockReason::PipeRead(pipe_id)),
            }
        }
        _ => SyscallOutcome::Return(EBADF),
    }
}

fn sys_write(slot: usize, fd: usize, buf_va: usize, len: usize) -> SyscallOutcome {
    if len == 0 {
        return SyscallOutcome::Return(0);
    }
    let kind = {
        let table = PROC_TABLE.get();
        let Some(p) = table.procs[slot].as_ref() else {
            return SyscallOutcome::Return(EINVAL);
        };
        match p.fds.get(fd).and_then(|f| f.as_ref()) {
            Some(k) => k.clone(),
            None => return SyscallOutcome::Return(EBADF),
        }
    };

    let capped = len.min(4096);
    let mut kbuf = Vec::with_capacity(capped);
    kbuf.resize(capped, 0);
    if let Err(e) = copy_from_cur_user(slot, buf_va, &mut kbuf) {
        return SyscallOutcome::Return(e);
    }

    match kind {
        FdKind::Stdout | FdKind::Stderr => {
            uart::write_bytes(&kbuf);
            SyscallOutcome::Return(capped as isize)
        }
        FdKind::File {
            path,
            offset,
            writable,
            append,
            ..
        } => {
            if !writable {
                return SyscallOutcome::Return(EBADF);
            }
            match ramfs::write_at(&path, offset, &kbuf, append) {
                Ok((written, new_off)) => {
                    if let Some(Some(FdKind::File { offset: off, .. })) = PROC_TABLE
                        .get_mut()
                        .procs[slot]
                        .as_mut()
                        .and_then(|p| p.fds.get_mut(fd))
                    {
                        *off = new_off;
                    }
                    SyscallOutcome::Return(written as isize)
                }
                Err(e) => SyscallOutcome::Return(e.errno()),
            }
        }
        FdKind::PipeWrite(pipe_id) => match pipe::write(pipe_id, &kbuf) {
            PipeWrite::Written(n) => {
                wake_pipe_readers(pipe_id);
                SyscallOutcome::Return(n as isize)
            }
            PipeWrite::BrokenPipe => SyscallOutcome::Return(EPIPE),
            PipeWrite::WouldBlock => SyscallOutcome::BlockRetry(BlockReason::PipeWrite(pipe_id)),
        },
        _ => SyscallOutcome::Return(EBADF),
    }
}

fn sys_open(slot: usize, path_ptr: usize, path_len: usize, flags: usize) -> SyscallOutcome {
    let abs = match read_user_path(slot, path_ptr, path_len) {
        Ok(p) => p,
        Err(e) => return SyscallOutcome::Return(e),
    };

    let mode = flags & 3;
    let readable = mode == O_RDONLY || mode == O_RDWR;
    let writable = mode == O_WRONLY || mode == O_RDWR;
    let create = (flags & O_CREAT) != 0;
    let truncate = (flags & O_TRUNC) != 0;
    let append = (flags & O_APPEND) != 0;

    let is_dir = match ramfs::open_or_create(&abs, create, truncate) {
        Ok(d) => d,
        Err(e) => return SyscallOutcome::Return(e.errno()),
    };
    if is_dir && writable {
        return SyscallOutcome::Return(-21); // EISDIR
    }

    let kind = FdKind::File {
        path: abs,
        offset: 0,
        readable,
        writable,
        append,
    };

    let table = PROC_TABLE.get_mut();
    let p = table.procs[slot].as_mut().unwrap();
    match p.alloc_fd(kind) {
        Some(fd) => SyscallOutcome::Return(fd as isize),
        None => SyscallOutcome::Return(EMFILE),
    }
}

fn sys_close(slot: usize, fd: usize) -> SyscallOutcome {
    let ev = {
        let table = PROC_TABLE.get_mut();
        let p = table.procs[slot].as_mut().unwrap();
        match p.close_fd(fd) {
            Ok(ev) => ev,
            Err(()) => return SyscallOutcome::Return(EBADF),
        }
    };
    if let Some((closed_write, pipe_id)) = ev {
        if closed_write {
            wake_pipe_readers(pipe_id);
        } else {
            wake_pipe_writers(pipe_id);
        }
    }
    SyscallOutcome::Return(0)
}

fn sys_stat(slot: usize, path_ptr: usize, path_len: usize, out_va: usize) -> SyscallOutcome {
    let abs = match read_user_path(slot, path_ptr, path_len) {
        Ok(p) => p,
        Err(e) => return SyscallOutcome::Return(e),
    };
    match ramfs::stat(&abs) {
        Ok(st) => {
            let bytes = unsafe {
                core::slice::from_raw_parts(
                    &st as *const ramfs::StatInfo as *const u8,
                    core::mem::size_of::<ramfs::StatInfo>(),
                )
            };
            match copy_to_cur_user(slot, out_va, bytes) {
                Ok(()) => SyscallOutcome::Return(0),
                Err(e) => SyscallOutcome::Return(e),
            }
        }
        Err(e) => SyscallOutcome::Return(e.errno()),
    }
}

fn sys_readdir(
    slot: usize,
    path_ptr: usize,
    path_len: usize,
    buf_va: usize,
    max_entries: usize,
) -> SyscallOutcome {
    let abs = match read_user_path(slot, path_ptr, path_len) {
        Ok(p) => p,
        Err(e) => return SyscallOutcome::Return(e),
    };
    let entries = match ramfs::readdir(&abs) {
        Ok(e) => e,
        Err(e) => return SyscallOutcome::Return(e.errno()),
    };

    let count = entries.len().min(max_entries);
    let entry_size = core::mem::size_of::<UserDirEntry>();
    for (i, item) in entries.iter().take(count).enumerate() {
        let mut name_buf = [0u8; 52];
        let nb = item.name.as_bytes();
        let n = nb.len().min(51);
        name_buf[..n].copy_from_slice(&nb[..n]);
        let uent = UserDirEntry {
            is_dir: if item.is_dir { 1 } else { 0 },
            name_len: n as u8,
            _pad: 0,
            size: item.size as u64,
            name: name_buf,
        };
        let bytes = unsafe {
            core::slice::from_raw_parts(&uent as *const UserDirEntry as *const u8, entry_size)
        };
        if let Err(e) = copy_to_cur_user(slot, buf_va + i * entry_size, bytes) {
            return SyscallOutcome::Return(e);
        }
    }
    SyscallOutcome::Return(count as isize)
}

fn sys_mkdir(slot: usize, path_ptr: usize, path_len: usize) -> SyscallOutcome {
    let abs = match read_user_path(slot, path_ptr, path_len) {
        Ok(p) => p,
        Err(e) => return SyscallOutcome::Return(e),
    };
    match ramfs::mkdir(&abs) {
        Ok(()) => SyscallOutcome::Return(0),
        Err(e) => SyscallOutcome::Return(e.errno()),
    }
}

fn sys_unlink(slot: usize, path_ptr: usize, path_len: usize, recursive: bool) -> SyscallOutcome {
    let abs = match read_user_path(slot, path_ptr, path_len) {
        Ok(p) => p,
        Err(e) => return SyscallOutcome::Return(e),
    };
    match ramfs::remove(&abs, recursive) {
        Ok(()) => SyscallOutcome::Return(0),
        Err(e) => SyscallOutcome::Return(e.errno()),
    }
}

fn sys_rename(
    slot: usize,
    src_ptr: usize,
    src_len: usize,
    dst_ptr: usize,
    dst_len: usize,
) -> SyscallOutcome {
    let src = match read_user_path(slot, src_ptr, src_len) {
        Ok(p) => p,
        Err(e) => return SyscallOutcome::Return(e),
    };
    let dst = match read_user_path(slot, dst_ptr, dst_len) {
        Ok(p) => p,
        Err(e) => return SyscallOutcome::Return(e),
    };
    match ramfs::rename(&src, &dst) {
        Ok(()) => SyscallOutcome::Return(0),
        Err(e) => SyscallOutcome::Return(e.errno()),
    }
}

fn sys_chdir(slot: usize, path_ptr: usize, path_len: usize) -> SyscallOutcome {
    let abs = match read_user_path(slot, path_ptr, path_len) {
        Ok(p) => p,
        Err(e) => return SyscallOutcome::Return(e),
    };
    if !ramfs::is_dir(&abs) {
        return SyscallOutcome::Return(-20); // ENOTDIR / ENOENT
    }
    PROC_TABLE.get_mut().procs[slot].as_mut().unwrap().cwd = abs;
    SyscallOutcome::Return(0)
}

fn sys_getcwd(slot: usize, buf_va: usize, buf_len: usize) -> SyscallOutcome {
    let cwd = PROC_TABLE.get().procs[slot].as_ref().unwrap().cwd.clone();
    let bytes = cwd.as_bytes();
    if bytes.len() > buf_len {
        return SyscallOutcome::Return(EINVAL);
    }
    match copy_to_cur_user(slot, buf_va, bytes) {
        Ok(()) => SyscallOutcome::Return(bytes.len() as isize),
        Err(e) => SyscallOutcome::Return(e),
    }
}

fn sys_pipe(slot: usize, fds_out_va: usize) -> SyscallOutcome {
    let Some(pipe_id) = pipe::create() else {
        return SyscallOutcome::Return(ENOMEM);
    };
    let (rfd, wfd) = {
        let table = PROC_TABLE.get_mut();
        let p = table.procs[slot].as_mut().unwrap();
        let Some(r) = p.alloc_fd(FdKind::PipeRead(pipe_id)) else {
            pipe::close_read(pipe_id);
            pipe::close_write(pipe_id);
            return SyscallOutcome::Return(EMFILE);
        };
        let Some(w) = p.alloc_fd(FdKind::PipeWrite(pipe_id)) else {
            let _ = p.close_fd(r);
            pipe::close_write(pipe_id);
            return SyscallOutcome::Return(EMFILE);
        };
        (r as i32, w as i32)
    };

    let pair = [rfd, wfd];
    let bytes = unsafe { core::slice::from_raw_parts(pair.as_ptr() as *const u8, 8) };
    if let Err(e) = copy_to_cur_user(slot, fds_out_va, bytes) {
        let p = PROC_TABLE.get_mut().procs[slot].as_mut().unwrap();
        let _ = p.close_fd(rfd as usize);
        let _ = p.close_fd(wfd as usize);
        return SyscallOutcome::Return(e);
    }
    SyscallOutcome::Return(0)
}

fn sys_spawn(
    slot: usize,
    path_ptr: usize,
    path_len: usize,
    argv_ptr: usize,
    argv_len: usize,
    stdin_fd: isize,
    stdout_fd: isize,
) -> SyscallOutcome {
    let abs = match read_user_path(slot, path_ptr, path_len) {
        Ok(p) => p,
        Err(e) => return SyscallOutcome::Return(e),
    };

    if argv_len > 2048 {
        return SyscallOutcome::Return(EINVAL);
    }

    let mut args: Vec<String> = Vec::new();
    if argv_len > 0 {
        let mut raw = Vec::with_capacity(argv_len);
        raw.resize(argv_len, 0);
        if let Err(e) = copy_from_cur_user(slot, argv_ptr, &mut raw) {
            return SyscallOutcome::Return(e);
        }
        for part in raw.split(|&b| b == 0) {
            if !part.is_empty() {
                if let Ok(s) = core::str::from_utf8(part) {
                    args.push(String::from(s));
                }
            }
        }
    }
    if args.is_empty() {
        args.push(abs.clone());
    }

    match spawn_from_current(&abs, &args, stdin_fd, stdout_fd) {
        Ok(child_pid) => SyscallOutcome::Return(child_pid as isize),
        Err(_) => SyscallOutcome::Return(-2), // ENOENT / load error
    }
}

fn sys_waitpid(slot: usize, target: isize) -> SyscallOutcome {
    let my_pid = PROC_TABLE.get().procs[slot].as_ref().unwrap().pid;

    // target == -2: non-blocking reap of any zombie child (returns reaped pid or 0)
    if target == -2 {
        return match try_reap_child(my_pid, 0) {
            Ok(Some((cpid, _))) => SyscallOutcome::Return(cpid as isize),
            Ok(None) | Err(()) => SyscallOutcome::Return(0),
        };
    }

    let target_pid = if target <= 0 { 0 } else { target as usize };
    match try_reap_child(my_pid, target_pid) {
        Ok(Some((_cpid, code))) => SyscallOutcome::Return(code as isize),
        Ok(None) => SyscallOutcome::BlockRetry(BlockReason::WaitPid(target_pid)),
        Err(()) => SyscallOutcome::Return(ECHILD),
    }
}

fn sys_ps(slot: usize, buf_va: usize, max_entries: usize) -> SyscallOutcome {
    let procs = list_procs();
    let count = procs.len().min(max_entries);
    let esize = core::mem::size_of::<UserProcInfo>();
    for (i, info) in procs.iter().take(count).enumerate() {
        let bytes =
            unsafe { core::slice::from_raw_parts(info as *const UserProcInfo as *const u8, esize) };
        if let Err(e) = copy_to_cur_user(slot, buf_va + i * esize, bytes) {
            return SyscallOutcome::Return(e);
        }
    }
    SyscallOutcome::Return(count as isize)
}

fn sys_meminfo(slot: usize, out_va: usize) -> SyscallOutcome {
    let info = mm::mem_info();
    let bytes = unsafe {
        core::slice::from_raw_parts(
            &info as *const mm::MemInfo as *const u8,
            core::mem::size_of::<mm::MemInfo>(),
        )
    };
    match copy_to_cur_user(slot, out_va, bytes) {
        Ok(()) => SyscallOutcome::Return(0),
        Err(e) => SyscallOutcome::Return(e),
    }
}

fn sys_sem_open(slot: usize, name_ptr: usize, name_len: usize, init_val: usize) -> SyscallOutcome {
    let name = {
        let table = PROC_TABLE.get();
        let p = table.procs[slot].as_ref().unwrap();
        let pt = p.page_table.as_ref().unwrap();
        match pt.read_user_string(name_ptr, name_len) {
            Ok(s) if !s.is_empty() && s.len() <= 64 => s,
            _ => return SyscallOutcome::Return(EINVAL),
        }
    };
    match semaphore::open(&name, init_val) {
        Some(id) => SyscallOutcome::Return(id as isize),
        None => SyscallOutcome::Return(ENOMEM),
    }
}

fn sys_sem_wait(slot: usize, sem_id: usize) -> SyscallOutcome {
    let pid = PROC_TABLE.get().procs[slot].as_ref().unwrap().pid;
    match semaphore::wait(sem_id, pid) {
        Ok(true) => SyscallOutcome::Return(0),
        Ok(false) => SyscallOutcome::BlockAdvance(BlockReason::Semaphore(sem_id), 0),
        Err(()) => SyscallOutcome::Return(EINVAL),
    }
}

fn sys_sem_post(sem_id: usize) -> SyscallOutcome {
    match semaphore::post(sem_id) {
        Ok(Some(woken_pid)) => {
            wake_pid(woken_pid);
            SyscallOutcome::Return(0)
        }
        Ok(None) => SyscallOutcome::Return(0),
        Err(()) => SyscallOutcome::Return(EINVAL),
    }
}

fn sys_sem_getval(slot: usize, sem_id: usize, waiters_out_va: usize) -> SyscallOutcome {
    let Some((count, waiters)) = semaphore::get_value(sem_id) else {
        return SyscallOutcome::Return(EINVAL);
    };
    if waiters_out_va != 0 {
        let w = waiters as u64;
        if let Err(e) = copy_to_cur_user(slot, waiters_out_va, &w.to_le_bytes()) {
            return SyscallOutcome::Return(e);
        }
    }
    SyscallOutcome::Return(count as isize)
}

fn sys_sem_unlink(slot: usize, name_ptr: usize, name_len: usize) -> SyscallOutcome {
    let name = {
        let table = PROC_TABLE.get();
        let p = table.procs[slot].as_ref().unwrap();
        let pt = p.page_table.as_ref().unwrap();
        match pt.read_user_string(name_ptr, name_len) {
            Ok(s) if !s.is_empty() && s.len() <= 64 => s,
            _ => return SyscallOutcome::Return(EINVAL),
        }
    };
    match semaphore::unlink(&name) {
        Ok(waiters) => {
            for pid in waiters {
                wake_pid(pid);
            }
            SyscallOutcome::Return(0)
        }
        Err(()) => SyscallOutcome::Return(EAGAIN),
    }
}
