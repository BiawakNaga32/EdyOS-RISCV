use alloc::string::String;
use alloc::vec::Vec;

use crate::csr::SATP_MODE_SV39;
use crate::mm::frame::{alloc_frame, dealloc_frame, PAGE_SIZE};

pub const PTE_V: u64 = 1 << 0;
pub const PTE_R: u64 = 1 << 1;
pub const PTE_W: u64 = 1 << 2;
pub const PTE_X: u64 = 1 << 3;
pub const PTE_U: u64 = 1 << 4;
pub const PTE_A: u64 = 1 << 6;
pub const PTE_D: u64 = 1 << 7;

#[inline]
const fn pa_to_pte(pa: usize, flags: u64) -> u64 {
    (((pa as u64) >> 12) << 10) | flags
}

#[inline]
const fn pte_to_pa(pte: u64) -> usize {
    (((pte >> 10) & 0x0fff_ffff_ffff) << 12) as usize
}

/// Sv39 per-process user virtual address space.
/// Tracks all allocated page-table frames and mapped data frames so Drop frees everything cleanly.
pub struct PageTable {
    root_pa: usize,
    table_frames: Vec<usize>,
    data_frames: Vec<usize>,
}

impl PageTable {
    pub fn new() -> Option<Self> {
        let root_pa = alloc_frame()?;
        let mut table_frames = Vec::new();
        table_frames.push(root_pa);
        Some(Self {
            root_pa,
            table_frames,
            data_frames: Vec::new(),
        })
    }

    pub fn satp(&self) -> u64 {
        SATP_MODE_SV39 | ((self.root_pa as u64) >> 12)
    }

    /// Track a data frame owned by this address space so it gets freed on process exit.
    pub fn track_data_frame(&mut self, pa: usize) {
        self.data_frames.push(pa);
    }

    /// Map a single 4 KiB user virtual page `va` -> `pa` with `flags` (PTE_R/W/X).
    pub fn map_page(&mut self, va: usize, pa: usize, flags: u64) -> Result<(), &'static str> {
        debug_assert!(va % PAGE_SIZE == 0 && pa % PAGE_SIZE == 0);
        let vpn = [
            (va >> 12) & 0x1ff,
            (va >> 21) & 0x1ff,
            (va >> 30) & 0x1ff,
        ];

        let mut table = self.root_pa as *mut u64;
        for level in (1..=2).rev() {
            let idx = vpn[level];
            let entry_ptr = unsafe { table.add(idx) };
            let entry = unsafe { *entry_ptr };
            if (entry & PTE_V) == 0 {
                let next_pa = alloc_frame().ok_or("out of physical memory for page table")?;
                self.table_frames.push(next_pa);
                unsafe {
                    *entry_ptr = pa_to_pte(next_pa, PTE_V);
                }
                table = next_pa as *mut u64;
            } else {
                table = pte_to_pa(entry) as *mut u64;
            }
        }

        let leaf_ptr = unsafe { table.add(vpn[0]) };
        let leaf_flags = PTE_V | PTE_U | PTE_A | PTE_D | flags;
        unsafe {
            *leaf_ptr = pa_to_pte(pa, leaf_flags);
        }
        Ok(())
    }

    /// Translate user virtual address `va` to `(pa, leaf_pte_flags)`.
    pub fn translate(&self, va: usize) -> Option<(usize, u64)> {
        let vpn = [
            (va >> 12) & 0x1ff,
            (va >> 21) & 0x1ff,
            (va >> 30) & 0x1ff,
        ];
        let mut table = self.root_pa as *const u64;
        for level in (0..=2).rev() {
            let entry = unsafe { *table.add(vpn[level]) };
            if (entry & PTE_V) == 0 {
                return None;
            }
            if (entry & (PTE_R | PTE_W | PTE_X)) != 0 {
                if (entry & PTE_U) == 0 {
                    return None;
                }
                let page_pa = pte_to_pa(entry);
                let offset = va & (PAGE_SIZE - 1);
                return Some((page_pa + offset, entry & 0xff));
            }
            table = pte_to_pa(entry) as *const u64;
        }
        None
    }

    pub fn copy_from_user(&self, mut src_va: usize, dst: &mut [u8]) -> Result<(), ()> {
        let mut offset = 0;
        while offset < dst.len() {
            let (pa, flags) = self.translate(src_va).ok_or(())?;
            if (flags & PTE_R) == 0 {
                return Err(());
            }
            let page_rem = PAGE_SIZE - (src_va & (PAGE_SIZE - 1));
            let chunk = page_rem.min(dst.len() - offset);
            unsafe {
                core::ptr::copy_nonoverlapping(pa as *const u8, dst.as_mut_ptr().add(offset), chunk);
            }
            src_va += chunk;
            offset += chunk;
        }
        Ok(())
    }

    pub fn copy_to_user(&self, mut dst_va: usize, src: &[u8]) -> Result<(), ()> {
        let mut offset = 0;
        while offset < src.len() {
            let (pa, flags) = self.translate(dst_va).ok_or(())?;
            if (flags & PTE_W) == 0 {
                return Err(());
            }
            let page_rem = PAGE_SIZE - (dst_va & (PAGE_SIZE - 1));
            let chunk = page_rem.min(src.len() - offset);
            unsafe {
                core::ptr::copy_nonoverlapping(src.as_ptr().add(offset), pa as *mut u8, chunk);
            }
            dst_va += chunk;
            offset += chunk;
        }
        Ok(())
    }

    /// Read a UTF-8 string of explicit length `len` from user virtual memory.
    pub fn read_user_string(&self, va: usize, len: usize) -> Result<String, ()> {
        if len > 4096 {
            return Err(());
        }
        let mut buf = Vec::with_capacity(len);
        buf.resize(len, 0);
        self.copy_from_user(va, &mut buf)?;
        String::from_utf8(buf).map_err(|_| ())
    }
}

impl Drop for PageTable {
    fn drop(&mut self) {
        for &pa in &self.data_frames {
            dealloc_frame(pa);
        }
        for &pa in &self.table_frames {
            dealloc_frame(pa);
        }
    }
}
