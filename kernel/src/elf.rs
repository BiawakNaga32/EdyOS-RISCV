use alloc::string::String;
use alloc::vec::Vec;

use crate::mm::frame::{alloc_frame, align_down, PAGE_SIZE};
use crate::mm::sv39::{PageTable, PTE_R, PTE_W, PTE_X};

const ELF_MAGIC: [u8; 4] = [0x7f, b'E', b'L', b'F'];
const ELFCLASS64: u8 = 2;
const ELFDATA2LSB: u8 = 1;
const ET_EXEC: u16 = 2;
const EM_RISCV: u16 = 243;
const PT_LOAD: u32 = 1;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;

pub const USER_STACK_TOP: usize = 0x4000_0000;
pub const USER_STACK_PAGES: usize = 8; // 32 KiB user stack

pub struct LoadedElf {
    pub page_table: PageTable,
    pub entry: u64,
    pub user_sp: u64,
    pub argc: u64,
    pub argv: u64,
}

#[inline]
fn read_u16(bytes: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([bytes[off], bytes[off + 1]])
}

#[inline]
fn read_u32(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

#[inline]
fn read_u64(bytes: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        bytes[off],
        bytes[off + 1],
        bytes[off + 2],
        bytes[off + 3],
        bytes[off + 4],
        bytes[off + 5],
        bytes[off + 6],
        bytes[off + 7],
    ])
}

/// Parse an ELF64 RISC-V executable, map all PT_LOAD segments + user stack into a fresh Sv39 PageTable,
/// and populate argc/argv on the user stack.
pub fn load_elf(elf_bytes: &[u8], args: &[String]) -> Result<LoadedElf, &'static str> {
    if elf_bytes.len() < 64 {
        return Err("ELF too small");
    }
    if elf_bytes[0..4] != ELF_MAGIC {
        return Err("invalid ELF magic");
    }
    if elf_bytes[4] != ELFCLASS64 || elf_bytes[5] != ELFDATA2LSB {
        return Err("unsupported ELF class/endianness");
    }
    let e_type = read_u16(elf_bytes, 16);
    let e_machine = read_u16(elf_bytes, 18);
    if e_type != ET_EXEC || e_machine != EM_RISCV {
        return Err("not a RISC-V executable ELF");
    }

    let e_entry = read_u64(elf_bytes, 24);
    let e_phoff = read_u64(elf_bytes, 32) as usize;
    let e_phentsize = read_u16(elf_bytes, 54) as usize;
    let e_phnum = read_u16(elf_bytes, 56) as usize;

    if e_phentsize < 56 || e_phoff + e_phnum * e_phentsize > elf_bytes.len() {
        return Err("invalid ELF program header table");
    }

    let mut pt = PageTable::new().ok_or("out of memory for user page table")?;

    for i in 0..e_phnum {
        let off = e_phoff + i * e_phentsize;
        let p_type = read_u32(elf_bytes, off);
        if p_type != PT_LOAD {
            continue;
        }
        let p_flags = read_u32(elf_bytes, off + 4);
        let p_offset = read_u64(elf_bytes, off + 8) as usize;
        let p_vaddr = read_u64(elf_bytes, off + 16) as usize;
        let p_filesz = read_u64(elf_bytes, off + 32) as usize;
        let p_memsz = read_u64(elf_bytes, off + 40) as usize;

        if p_memsz < p_filesz || p_offset + p_filesz > elf_bytes.len() {
            return Err("invalid ELF segment bounds");
        }
        if p_memsz == 0 {
            continue;
        }

        let mut pte_flags = 0u64;
        if (p_flags & PF_R) != 0 {
            pte_flags |= PTE_R;
        }
        if (p_flags & PF_W) != 0 {
            pte_flags |= PTE_W;
        }
        if (p_flags & PF_X) != 0 {
            pte_flags |= PTE_X;
        }

        let start_page = align_down(p_vaddr, PAGE_SIZE);
        let end_va = p_vaddr + p_memsz;

        let mut page_va = start_page;
        while page_va < end_va {
            let page_pa = if let Some((existing_pa, existing_flags)) = pt.translate(page_va) {
                let merged = (existing_flags & (PTE_R | PTE_W | PTE_X)) | pte_flags;
                pt.map_page(page_va, existing_pa, merged)?;
                existing_pa
            } else {
                let frame = alloc_frame().ok_or("out of memory for ELF segment")?;
                pt.track_data_frame(frame);
                pt.map_page(page_va, frame, pte_flags)?;
                frame
            };

            // Determine overlap between this page and the initialized file portion [p_vaddr, p_vaddr + p_filesz)
            let file_end_va = p_vaddr + p_filesz;
            let copy_start_va = page_va.max(p_vaddr);
            let copy_end_va = (page_va + PAGE_SIZE).min(file_end_va);
            if copy_start_va < copy_end_va {
                let dst_off = copy_start_va - page_va;
                let src_off = p_offset + (copy_start_va - p_vaddr);
                let len = copy_end_va - copy_start_va;
                unsafe {
                    core::ptr::copy_nonoverlapping(
                        elf_bytes.as_ptr().add(src_off),
                        (page_pa + dst_off) as *mut u8,
                        len,
                    );
                }
            }

            page_va += PAGE_SIZE;
        }
    }

    // Allocate & map user stack
    let stack_bottom = USER_STACK_TOP - USER_STACK_PAGES * PAGE_SIZE;
    for i in 0..USER_STACK_PAGES {
        let frame = alloc_frame().ok_or("out of memory for user stack")?;
        pt.track_data_frame(frame);
        pt.map_page(stack_bottom + i * PAGE_SIZE, frame, PTE_R | PTE_W)?;
    }

    // Place argv strings & pointer array on user stack
    let mut sp = USER_STACK_TOP;
    let mut arg_vas: Vec<u64> = Vec::with_capacity(args.len());
    for arg in args {
        let bytes = arg.as_bytes();
        let total = bytes.len() + 1; // include NUL terminator
        sp -= total;
        if sp < stack_bottom + 256 {
            return Err("argv too large for user stack");
        }
        pt.copy_to_user(sp, bytes).map_err(|_| "stack copy failed")?;
        pt.copy_to_user(sp + bytes.len(), &[0u8]).map_err(|_| "stack nul failed")?;
        arg_vas.push(sp as u64);
    }

    // Align down to 8 bytes, reserve space for (argc + 1) pointers, then align to 16 bytes
    sp &= !7;
    let ptrs_size = (arg_vas.len() + 1) * 8;
    sp = (sp - ptrs_size) & !15;
    let argv_va = sp as u64;

    for (idx, &va) in arg_vas.iter().enumerate() {
        pt.copy_to_user(sp + idx * 8, &va.to_le_bytes())
            .map_err(|_| "argv ptr copy failed")?;
    }
    pt.copy_to_user(sp + arg_vas.len() * 8, &0u64.to_le_bytes())
        .map_err(|_| "argv null copy failed")?;

    Ok(LoadedElf {
        page_table: pt,
        entry: e_entry,
        user_sp: sp as u64,
        argc: arg_vas.len() as u64,
        argv: argv_va,
    })
}
