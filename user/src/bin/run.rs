#![no_std]
#![no_main]

use ulib::*;

entry!(main);

fn u16_le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn u32_le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn u64_le(b: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        b[off],
        b[off + 1],
        b[off + 2],
        b[off + 3],
        b[off + 4],
        b[off + 5],
        b[off + 6],
        b[off + 7],
    ])
}

fn inspect_elf(path: &str, print_details: bool) -> Result<(), i32> {
    let fd = open(path, O_RDONLY);
    if fd < 0 {
        eprintln!("run: cannot open '{}': no such file", path);
        return Err(1);
    }
    let mut hdr = [0u8; 1024];
    let n = read(fd as usize, &mut hdr);
    close(fd as usize);

    if n < 64 {
        eprintln!("run: '{}' is too small to be an ELF binary", path);
        return Err(1);
    }
    let data = &hdr[..n as usize];
    if data[0..4] != [0x7f, b'E', b'L', b'F'] || data[4] != 2 || data[5] != 1 {
        eprintln!("run: '{}' is not a valid ELF64 little-endian binary", path);
        return Err(1);
    }
    let e_type = u16_le(data, 16);
    let e_machine = u16_le(data, 18);
    if e_type != 2 || e_machine != 243 {
        eprintln!("run: '{}' is not a RISC-V64 executable ELF", path);
        return Err(1);
    }

    if print_details {
        let e_entry = u64_le(data, 24);
        let e_phoff = u64_le(data, 32) as usize;
        let e_phentsize = u16_le(data, 54) as usize;
        let e_phnum = u16_le(data, 56) as usize;

        eprintln!("[run] ELF64 RISC-V Executable: {}", path);
        eprintln!("      Entry: {:#010x}, Program Headers: {}", e_entry, e_phnum);
        for i in 0..e_phnum {
            let off = e_phoff + i * e_phentsize;
            if off + 56 > data.len() {
                break;
            }
            let p_type = u32_le(data, off);
            if p_type != 1 {
                continue;
            }
            let p_flags = u32_le(data, off + 4);
            let p_offset = u64_le(data, off + 8);
            let p_vaddr = u64_le(data, off + 16);
            let p_filesz = u64_le(data, off + 32);
            let p_memsz = u64_le(data, off + 40);
            let r = if (p_flags & 4) != 0 { 'R' } else { '-' };
            let w = if (p_flags & 2) != 0 { 'W' } else { '-' };
            let x = if (p_flags & 1) != 0 { 'X' } else { '-' };
            eprintln!(
                "      PT_LOAD off={:#08x} vaddr={:#010x} filesz={:#x} memsz={:#x} {}{}{}",
                p_offset, p_vaddr, p_filesz, p_memsz, r, w, x
            );
        }
    }

    Ok(())
}

fn main(args: &[&str]) -> i32 {
    if args.len() < 2 {
        eprintln!("usage: run [-v | -i] <elf-path> [args...]");
        eprintln!("  -v  verbose: show ELF64 headers & PT_LOAD segments before running");
        eprintln!("  -i  info only: inspect ELF64 headers without executing");
        return 1;
    }

    let mut verbose = false;
    let mut info_only = false;
    let mut idx = 1;

    while idx < args.len() {
        match args[idx] {
            "-v" => {
                verbose = true;
                idx += 1;
            }
            "-i" => {
                info_only = true;
                verbose = true;
                idx += 1;
            }
            _ => break,
        }
    }

    if idx >= args.len() {
        eprintln!("run: missing <elf-path>");
        return 1;
    }

    let path = args[idx];
    if let Err(code) = inspect_elf(path, verbose) {
        return code;
    }
    if info_only {
        return 0;
    }

    let child_args = &args[idx..];
    let pid = spawn(path, child_args, -1, -1);
    if pid < 0 {
        eprintln!("run: failed to load and execute '{}'", path);
        return 1;
    }

    let exit_code = waitpid(pid);
    if verbose {
        eprintln!("[run] pid {} exited with status {}", pid, exit_code);
    }
    exit_code as i32
}
