use core::alloc::{GlobalAlloc, Layout};
use core::mem::size_of;
use core::ptr::null_mut;

use crate::sync::cell::KernelCell;

#[repr(C)]
struct FreeBlock {
    size: usize,
    next: *mut FreeBlock,
}

const MIN_BLOCK: usize = size_of::<FreeBlock>();
const HEADER_ALIGN: usize = 16;
const _: () = assert!(MIN_BLOCK == HEADER_ALIGN);

struct LinkedHeap {
    head: *mut FreeBlock,
    total_bytes: usize,
    used_bytes: usize,
}

impl LinkedHeap {
    const fn new() -> Self {
        Self {
            head: null_mut(),
            total_bytes: 0,
            used_bytes: 0,
        }
    }

    unsafe fn init(&mut self, start: usize, size: usize) {
        let aligned_start = (start + HEADER_ALIGN - 1) & !(HEADER_ALIGN - 1);
        let diff = aligned_start - start;
        if size <= diff + MIN_BLOCK {
            return;
        }
        let usable = (size - diff) & !(HEADER_ALIGN - 1);
        let block = aligned_start as *mut FreeBlock;
        (*block).size = usable;
        (*block).next = null_mut();
        self.head = block;
        self.total_bytes = usable;
        self.used_bytes = 0;
    }

    unsafe fn alloc(&mut self, layout: Layout) -> *mut u8 {
        let align = layout.align().max(HEADER_ALIGN);
        let req_size = layout.size().max(MIN_BLOCK);
        let req_size = (req_size + HEADER_ALIGN - 1) & !(HEADER_ALIGN - 1);

        let mut prev: *mut FreeBlock = null_mut();
        let mut curr = self.head;

        while !curr.is_null() {
            let block_start = curr as usize;
            let block_size = (*curr).size;
            let block_end = block_start + block_size;

            let aligned_start = (block_start + align - 1) & !(align - 1);
            let prefix = aligned_start - block_start;

            // If we need a prefix gap, make sure it can hold a FreeBlock header.
            let alloc_start = if prefix == 0 || prefix >= MIN_BLOCK {
                aligned_start
            } else {
                let next_aligned = ((block_start + MIN_BLOCK) + align - 1) & !(align - 1);
                next_aligned
            };

            let alloc_end = alloc_start.saturating_add(req_size);
            if alloc_end <= block_end {
                let actual_prefix = alloc_start - block_start;
                let suffix = block_end - alloc_end;
                let next_block = (*curr).next;

                // Determine trailing free block if large enough.
                let tail_node = if suffix >= MIN_BLOCK {
                    let s = alloc_end as *mut FreeBlock;
                    (*s).size = suffix;
                    (*s).next = next_block;
                    s
                } else {
                    next_block
                };

                let allocated_span = if suffix >= MIN_BLOCK {
                    req_size
                } else {
                    block_end - alloc_start
                };

                if actual_prefix >= MIN_BLOCK {
                    (*curr).size = actual_prefix;
                    (*curr).next = tail_node;
                } else if !prev.is_null() {
                    (*prev).next = tail_node;
                } else {
                    self.head = tail_node;
                }

                self.used_bytes += allocated_span;
                return alloc_start as *mut u8;
            }

            prev = curr;
            curr = (*curr).next;
        }

        null_mut()
    }

    unsafe fn dealloc(&mut self, ptr: *mut u8, layout: Layout) {
        if ptr.is_null() {
            return;
        }
        let size = layout.size().max(MIN_BLOCK);
        let size = (size + HEADER_ALIGN - 1) & !(HEADER_ALIGN - 1);
        let addr = ptr as usize;

        self.used_bytes = self.used_bytes.saturating_sub(size);

        // Insert into address-sorted free list for coalescing.
        let mut prev: *mut FreeBlock = null_mut();
        let mut curr = self.head;
        while !curr.is_null() && (curr as usize) < addr {
            prev = curr;
            curr = (*curr).next;
        }

        let new_block = addr as *mut FreeBlock;
        (*new_block).size = size;
        (*new_block).next = curr;

        // Coalesce with next block if adjacent.
        if !curr.is_null() && addr + (*new_block).size == curr as usize {
            (*new_block).size += (*curr).size;
            (*new_block).next = (*curr).next;
        }

        // Coalesce with previous block if adjacent.
        if !prev.is_null() {
            if (prev as usize) + (*prev).size == addr {
                (*prev).size += (*new_block).size;
                (*prev).next = (*new_block).next;
            } else {
                (*prev).next = new_block;
            }
        } else {
            self.head = new_block;
        }
    }
}

pub struct KernelHeap {
    inner: KernelCell<LinkedHeap>,
}

impl KernelHeap {
    pub const fn new() -> Self {
        Self {
            inner: KernelCell::new(LinkedHeap::new()),
        }
    }
}

unsafe impl GlobalAlloc for KernelHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.inner.get_mut().alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        self.inner.get_mut().dealloc(ptr, layout);
    }
}

#[global_allocator]
pub static ALLOCATOR: KernelHeap = KernelHeap::new();

pub fn init(start: usize, size: usize) {
    unsafe {
        ALLOCATOR.inner.get_mut().init(start, size);
    }
}

pub fn stats() -> (usize, usize) {
    let h = ALLOCATOR.inner.get();
    (h.total_bytes, h.used_bytes)
}
