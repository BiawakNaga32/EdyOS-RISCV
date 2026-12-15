pub mod frame;
pub mod heap;
pub mod sv39;

use frame::{align_up, PAGE_SIZE};

/// QEMU virt default RAM: 128 MiB starting at 0x8000_0000.
pub const PHYSTOP: usize = 0x8800_0000;
/// Reserve 8 MiB for kernel heap (alloc: RAMFS, process tables, pipes, semaphores).
pub const KERNEL_HEAP_SIZE: usize = 8 * 1024 * 1024;

extern "C" {
    static _kernel_end: u8;
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MemInfo {
    pub total_frames: u64,
    pub free_frames: u64,
    pub heap_total: u64,
    pub heap_used: u64,
}

pub fn init() {
    let kernel_end = unsafe { &_kernel_end as *const u8 as usize };
    let heap_start = align_up(kernel_end, PAGE_SIZE);
    let heap_end = heap_start + KERNEL_HEAP_SIZE;
    assert!(heap_end < PHYSTOP, "kernel image exceeds RAM");

    heap::init(heap_start, KERNEL_HEAP_SIZE);
    frame::init(heap_end, PHYSTOP);
}

pub fn mem_info() -> MemInfo {
    let (total_frames, free_frames) = frame::stats();
    let (heap_total, heap_used) = heap::stats();
    MemInfo {
        total_frames: total_frames as u64,
        free_frames: free_frames as u64,
        heap_total: heap_total as u64,
        heap_used: heap_used as u64,
    }
}
