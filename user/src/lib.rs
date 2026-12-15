#![no_std]

use core::arch::asm;
use core::fmt::{self, Write};
use core::panic::PanicInfo;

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

pub const O_RDONLY: usize = 0;
pub const O_WRONLY: usize = 1;
pub const O_RDWR: usize = 2;
pub const O_CREAT: usize = 4;
pub const O_TRUNC: usize = 8;
pub const O_APPEND: usize = 16;

pub const STDIN: usize = 0;
pub const STDOUT: usize = 1;
pub const STDERR: usize = 2;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StatInfo {
    pub is_dir: u32,
    pub _pad: u32,
    pub size: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DirEntry {
    pub is_dir: u8,
    pub name_len: u8,
    pub _pad: u16,
    pub size: u64,
    pub name: [u8; 52],
}

impl Default for DirEntry {
    fn default() -> Self {
        Self {
            is_dir: 0,
            name_len: 0,
            _pad: 0,
            size: 0,
            name: [0; 52],
        }
    }
}

impl DirEntry {
    pub fn name_str(&self) -> &str {
        let len = (self.name_len as usize).min(52);
        core::str::from_utf8(&self.name[..len]).unwrap_or("?")
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ProcInfo {
    pub pid: u32,
    pub ppid: u32,
    pub state: u32,
    pub _pad: u32,
    pub name: [u8; 32],
}

impl Default for ProcInfo {
    fn default() -> Self {
        Self {
            pid: 0,
            ppid: 0,
            state: 0,
            _pad: 0,
            name: [0; 32],
        }
    }
}

impl ProcInfo {
    pub fn name_str(&self) -> &str {
        let len = self.name.iter().position(|&b| b == 0).unwrap_or(32);
        core::str::from_utf8(&self.name[..len]).unwrap_or("?")
    }

    pub fn state_str(&self) -> &'static str {
        match self.state {
            0 => "READY",
            1 => "RUNNING",
            2 => "WAIT_IO",
            3 => "SLEEP",
            4 => "WAITPID",
            5 => "WAIT_SEM",
            6 => "PIPE_RD",
            7 => "PIPE_WR",
            8 => "ZOMBIE",
            _ => "UNKNOWN",
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MemInfo {
    pub total_frames: u64,
    pub free_frames: u64,
    pub heap_total: u64,
    pub heap_used: u64,
}

#[inline(always)]
pub fn syscall6(id: usize, a0: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> isize {
    let ret: isize;
    unsafe {
        asm!(
            "ecall",
            inout("a0") a0 => ret,
            in("a1") a1,
            in("a2") a2,
            in("a3") a3,
            in("a4") a4,
            in("a5") a5,
            in("a7") id,
            options(nostack)
        );
    }
    ret
}

#[inline(always)]
pub fn syscall3(id: usize, a0: usize, a1: usize, a2: usize) -> isize {
    syscall6(id, a0, a1, a2, 0, 0, 0)
}

#[inline(always)]
pub fn syscall2(id: usize, a0: usize, a1: usize) -> isize {
    syscall6(id, a0, a1, 0, 0, 0, 0)
}

#[inline(always)]
pub fn syscall1(id: usize, a0: usize) -> isize {
    syscall6(id, a0, 0, 0, 0, 0, 0)
}

#[inline(always)]
pub fn syscall0(id: usize) -> isize {
    syscall6(id, 0, 0, 0, 0, 0, 0)
}

pub fn read(fd: usize, buf: &mut [u8]) -> isize {
    syscall3(SYS_READ, fd, buf.as_mut_ptr() as usize, buf.len())
}

pub fn write(fd: usize, buf: &[u8]) -> isize {
    let mut off = 0;
    while off < buf.len() {
        let n = syscall3(SYS_WRITE, fd, unsafe { buf.as_ptr().add(off) } as usize, buf.len() - off);
        if n <= 0 {
            return if off > 0 { off as isize } else { n };
        }
        off += n as usize;
    }
    off as isize
}

pub fn open(path: &str, flags: usize) -> isize {
    syscall3(SYS_OPEN, path.as_ptr() as usize, path.len(), flags)
}

pub fn close(fd: usize) -> isize {
    syscall1(SYS_CLOSE, fd)
}

pub fn stat(path: &str, out: &mut StatInfo) -> isize {
    syscall3(
        SYS_STAT,
        path.as_ptr() as usize,
        path.len(),
        out as *mut StatInfo as usize,
    )
}

pub fn readdir(path: &str, out: &mut [DirEntry]) -> isize {
    syscall6(
        SYS_READDIR,
        path.as_ptr() as usize,
        path.len(),
        out.as_mut_ptr() as usize,
        out.len(),
        0,
        0,
    )
}

pub fn mkdir(path: &str) -> isize {
    syscall2(SYS_MKDIR, path.as_ptr() as usize, path.len())
}

pub fn unlink(path: &str, recursive: bool) -> isize {
    syscall3(
        SYS_UNLINK,
        path.as_ptr() as usize,
        path.len(),
        if recursive { 1 } else { 0 },
    )
}

pub fn rename(src: &str, dst: &str) -> isize {
    syscall6(
        SYS_RENAME,
        src.as_ptr() as usize,
        src.len(),
        dst.as_ptr() as usize,
        dst.len(),
        0,
        0,
    )
}

pub fn chdir(path: &str) -> isize {
    syscall2(SYS_CHDIR, path.as_ptr() as usize, path.len())
}

pub fn getcwd(buf: &mut [u8]) -> isize {
    syscall2(SYS_GETCWD, buf.as_mut_ptr() as usize, buf.len())
}

pub fn pipe(fds: &mut [i32; 2]) -> isize {
    syscall1(SYS_PIPE, fds.as_mut_ptr() as usize)
}

pub fn spawn(path: &str, args: &[&str], stdin_fd: isize, stdout_fd: isize) -> isize {
    let mut argv_buf = [0u8; 1024];
    let mut pos = 0;
    for &arg in args {
        let b = arg.as_bytes();
        if pos + b.len() + 1 > argv_buf.len() {
            break;
        }
        argv_buf[pos..pos + b.len()].copy_from_slice(b);
        pos += b.len();
        argv_buf[pos] = 0;
        pos += 1;
    }
    syscall6(
        SYS_SPAWN,
        path.as_ptr() as usize,
        path.len(),
        argv_buf.as_ptr() as usize,
        pos,
        stdin_fd as usize,
        stdout_fd as usize,
    )
}

pub fn waitpid(pid: isize) -> isize {
    syscall1(SYS_WAITPID, pid as usize)
}

pub fn exit(code: i32) -> ! {
    syscall1(SYS_EXIT, code as usize);
    loop {}
}

pub fn yield_now() {
    syscall0(SYS_YIELD);
}

pub fn sleep(ms: usize) {
    syscall1(SYS_SLEEP, ms);
}

pub fn getpid() -> usize {
    syscall0(SYS_GETPID) as usize
}

pub fn kill(pid: usize) -> isize {
    syscall1(SYS_KILL, pid)
}

pub fn ps(out: &mut [ProcInfo]) -> isize {
    syscall2(SYS_PS, out.as_mut_ptr() as usize, out.len())
}

pub fn uptime_ms() -> usize {
    syscall0(SYS_UPTIME) as usize
}

pub fn meminfo(out: &mut MemInfo) -> isize {
    syscall1(SYS_MEMINFO, out as *mut MemInfo as usize)
}

pub fn sem_open(name: &str, init_val: usize) -> isize {
    syscall3(SYS_SEM_OPEN, name.as_ptr() as usize, name.len(), init_val)
}

pub fn sem_wait(sem_id: usize) -> isize {
    syscall1(SYS_SEM_WAIT, sem_id)
}

pub fn sem_post(sem_id: usize) -> isize {
    syscall1(SYS_SEM_POST, sem_id)
}

pub fn sem_getval(sem_id: usize, waiters: Option<&mut u64>) -> isize {
    let ptr = match waiters {
        Some(w) => w as *mut u64 as usize,
        None => 0,
    };
    syscall2(SYS_SEM_GETVAL, sem_id, ptr)
}

pub fn sem_unlink(name: &str) -> isize {
    syscall2(SYS_SEM_UNLINK, name.as_ptr() as usize, name.len())
}

pub fn shutdown() -> ! {
    syscall1(SYS_POWER, 0);
    loop {}
}

pub fn reboot() -> ! {
    syscall1(SYS_POWER, 1);
    loop {}
}

pub struct FdWriter {
    fd: usize,
    buf: [u8; 256],
    len: usize,
}

impl FdWriter {
    pub fn new(fd: usize) -> Self {
        Self {
            fd,
            buf: [0; 256],
            len: 0,
        }
    }

    pub fn flush(&mut self) {
        if self.len > 0 {
            write(self.fd, &self.buf[..self.len]);
            self.len = 0;
        }
    }
}

impl Drop for FdWriter {
    fn drop(&mut self) {
        self.flush();
    }
}

impl Write for FdWriter {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for &b in s.as_bytes() {
            if self.len == self.buf.len() {
                self.flush();
            }
            self.buf[self.len] = b;
            self.len += 1;
        }
        Ok(())
    }
}

pub fn _print(args: fmt::Arguments) {
    let mut w = FdWriter::new(STDOUT);
    let _ = w.write_fmt(args);
}

pub fn _eprint(args: fmt::Arguments) {
    let mut w = FdWriter::new(STDERR);
    let _ = w.write_fmt(args);
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => ($crate::_print(format_args!($($arg)*)));
}

#[macro_export]
macro_rules! println {
    () => ($crate::print!("\n"));
    ($($arg:tt)*) => ($crate::print!("{}\n", format_args!($($arg)*)));
}

#[macro_export]
macro_rules! eprintln {
    () => ($crate::_eprint(format_args!("\n")));
    ($($arg:tt)*) => ($crate::_eprint(format_args!("{}\n", format_args!($($arg)*))));
}

/// Helper to parse positive integers in no_std user space.
pub fn parse_usize(s: &str) -> Option<usize> {
    if s.is_empty() {
        return None;
    }
    let mut val: usize = 0;
    for &b in s.as_bytes() {
        if !b.is_ascii_digit() {
            return None;
        }
        val = val.checked_mul(10)?.checked_add((b - b'0') as usize)?;
    }
    Some(val)
}

/// Convert raw `(argc, argv)` pushed by kernel ELF loader into a `&[&str]` slice and run `main`.
pub unsafe fn run_entry(argc: usize, argv: *const *const u8, main_fn: fn(&[&str]) -> i32) -> ! {
    let mut args: [&str; 32] = [""; 32];
    let n = argc.min(32);
    for i in 0..n {
        let ptr = *argv.add(i);
        if !ptr.is_null() {
            let mut len = 0;
            while *ptr.add(len) != 0 && len < 256 {
                len += 1;
            }
            let slice = core::slice::from_raw_parts(ptr, len);
            args[i] = core::str::from_utf8(slice).unwrap_or("");
        }
    }
    let code = main_fn(&args[..n]);
    exit(code);
}

#[macro_export]
macro_rules! entry {
    ($main:ident) => {
        core::arch::global_asm!(
            ".section .text.entry",
            ".global _start",
            "_start:",
            "    call __ulib_start",
        );

        #[no_mangle]
        pub extern "C" fn __ulib_start(argc: usize, argv: *const *const u8) -> ! {
            unsafe { $crate::run_entry(argc, argv, $main) }
        }
    };
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    eprintln!("[user panic] {}", info);
    exit(101);
}
