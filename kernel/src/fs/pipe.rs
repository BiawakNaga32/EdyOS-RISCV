use alloc::collections::VecDeque;

use crate::sync::cell::KernelCell;

const MAX_PIPES: usize = 32;
const PIPE_BUF_CAP: usize = 4096;

struct Pipe {
    buf: VecDeque<u8>,
    readers: usize,
    writers: usize,
}

impl Pipe {
    fn new() -> Self {
        Self {
            buf: VecDeque::with_capacity(256),
            readers: 1,
            writers: 1,
        }
    }
}

pub enum PipeRead {
    Data(usize),
    Eof,
    WouldBlock,
}

pub enum PipeWrite {
    Written(usize),
    BrokenPipe,
    WouldBlock,
}

struct PipeTable {
    slots: [Option<Pipe>; MAX_PIPES],
}

impl PipeTable {
    const fn new() -> Self {
        const NONE: Option<Pipe> = None;
        Self {
            slots: [NONE; MAX_PIPES],
        }
    }
}

static PIPES: KernelCell<PipeTable> = KernelCell::new(PipeTable::new());

pub fn create() -> Option<usize> {
    let table = PIPES.get_mut();
    for (i, slot) in table.slots.iter_mut().enumerate() {
        if slot.is_none() {
            *slot = Some(Pipe::new());
            return Some(i);
        }
    }
    None
}

pub fn clone_read(id: usize) {
    if let Some(Some(p)) = PIPES.get_mut().slots.get_mut(id) {
        p.readers += 1;
    }
}

pub fn clone_write(id: usize) {
    if let Some(Some(p)) = PIPES.get_mut().slots.get_mut(id) {
        p.writers += 1;
    }
}

pub fn close_read(id: usize) {
    let table = PIPES.get_mut();
    if let Some(slot) = table.slots.get_mut(id) {
        if let Some(p) = slot {
            p.readers = p.readers.saturating_sub(1);
            if p.readers == 0 && p.writers == 0 {
                *slot = None;
            }
        }
    }
}

pub fn close_write(id: usize) {
    let table = PIPES.get_mut();
    if let Some(slot) = table.slots.get_mut(id) {
        if let Some(p) = slot {
            p.writers = p.writers.saturating_sub(1);
            if p.readers == 0 && p.writers == 0 {
                *slot = None;
            }
        }
    }
}

pub fn read(id: usize, dst: &mut [u8]) -> PipeRead {
    let table = PIPES.get_mut();
    let Some(Some(p)) = table.slots.get_mut(id) else {
        return PipeRead::Eof;
    };
    if !p.buf.is_empty() {
        let mut n = 0;
        while n < dst.len() {
            if let Some(b) = p.buf.pop_front() {
                dst[n] = b;
                n += 1;
            } else {
                break;
            }
        }
        PipeRead::Data(n)
    } else if p.writers == 0 {
        PipeRead::Eof
    } else {
        PipeRead::WouldBlock
    }
}

pub fn write(id: usize, src: &[u8]) -> PipeWrite {
    let table = PIPES.get_mut();
    let Some(Some(p)) = table.slots.get_mut(id) else {
        return PipeWrite::BrokenPipe;
    };
    if p.readers == 0 {
        return PipeWrite::BrokenPipe;
    }
    let avail = PIPE_BUF_CAP.saturating_sub(p.buf.len());
    if avail == 0 {
        return PipeWrite::WouldBlock;
    }
    let n = avail.min(src.len());
    for &b in &src[..n] {
        p.buf.push_back(b);
    }
    PipeWrite::Written(n)
}
