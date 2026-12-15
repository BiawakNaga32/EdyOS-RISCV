use crate::sync::cell::KernelCell;

pub const PAGE_SIZE: usize = 4096;

#[inline]
pub const fn align_up(addr: usize, align: usize) -> usize {
    (addr + align - 1) & !(align - 1)
}

#[inline]
pub const fn align_down(addr: usize, align: usize) -> usize {
    addr & !(align - 1)
}

#[repr(C)]
struct FreeNode {
    next: *mut FreeNode,
}

struct FrameAllocator {
    head: *mut FreeNode,
    total_frames: usize,
    free_frames: usize,
}

impl FrameAllocator {
    const fn new() -> Self {
        Self {
            head: core::ptr::null_mut(),
            total_frames: 0,
            free_frames: 0,
        }
    }

    fn init(&mut self, start_pa: usize, end_pa: usize) {
        let mut addr = align_up(start_pa, PAGE_SIZE);
        let end = align_down(end_pa, PAGE_SIZE);
        while addr + PAGE_SIZE <= end {
            self.push(addr);
            self.total_frames += 1;
            addr += PAGE_SIZE;
        }
    }

    fn push(&mut self, pa: usize) {
        let node = pa as *mut FreeNode;
        unsafe {
            (*node).next = self.head;
        }
        self.head = node;
        self.free_frames += 1;
    }

    fn pop(&mut self) -> Option<usize> {
        if self.head.is_null() {
            return None;
        }
        let node = self.head;
        unsafe {
            self.head = (*node).next;
            core::ptr::write_bytes(node as *mut u8, 0, PAGE_SIZE);
        }
        self.free_frames -= 1;
        Some(node as usize)
    }
}

static FRAME_ALLOC: KernelCell<FrameAllocator> = KernelCell::new(FrameAllocator::new());

pub fn init(start_pa: usize, end_pa: usize) {
    FRAME_ALLOC.get_mut().init(start_pa, end_pa);
}

/// Allocate a zeroed 4 KiB physical page frame.
pub fn alloc_frame() -> Option<usize> {
    FRAME_ALLOC.get_mut().pop()
}

/// Return a 4 KiB physical page frame to the free list.
pub fn dealloc_frame(pa: usize) {
    debug_assert!(pa % PAGE_SIZE == 0 && pa != 0);
    FRAME_ALLOC.get_mut().push(pa);
}

pub fn stats() -> (usize, usize) {
    let fa = FRAME_ALLOC.get();
    (fa.total_frames, fa.free_frames)
}
