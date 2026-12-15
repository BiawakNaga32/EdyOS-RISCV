#![no_std]
#![no_main]

use ulib::*;

entry!(main);

fn is_elf_file(path: &str) -> bool {
    let fd = open(path, O_RDONLY);
    if fd < 0 {
        return false;
    }
    let mut magic = [0u8; 4];
    let n = read(fd as usize, &mut magic);
    close(fd as usize);
    n == 4 && magic == [0x7f, b'E', b'L', b'F']
}

fn join_path<'a>(dir: &str, name: &str, buf: &'a mut [u8; 192]) -> &'a str {
    let mut pos = 0;
    let db = dir.as_bytes();
    let dlen = db.len().min(buf.len());
    buf[..dlen].copy_from_slice(&db[..dlen]);
    pos += dlen;
    if pos > 0 && buf[pos - 1] != b'/' && pos < buf.len() {
        buf[pos] = b'/';
        pos += 1;
    }
    let nb = name.as_bytes();
    let nlen = nb.len().min(buf.len() - pos);
    buf[pos..pos + nlen].copy_from_slice(&nb[..nlen]);
    pos += nlen;
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

fn main(args: &[&str]) -> i32 {
    let mut long_fmt = false;
    let mut one_per_line = false;
    let mut target = ".";

    for &arg in &args[1..] {
        if arg == "-l" || arg == "-la" || arg == "-al" {
            long_fmt = true;
        } else if arg == "-1" {
            one_per_line = true;
        } else if !arg.starts_with('-') {
            target = arg;
        }
    }

    let mut st = StatInfo::default();
    if stat(target, &mut st) < 0 {
        eprintln!("ls: cannot access '{}': no such file or directory", target);
        return 1;
    }

    if st.is_dir == 0 {
        if long_fmt {
            let mode = if is_elf_file(target) {
                "-rwxr-xr-x"
            } else {
                "-rw-r--r--"
            };
            println!("{} {:>8}  {}", mode, st.size, target);
        } else {
            println!("{}", target);
        }
        return 0;
    }

    let mut entries = [DirEntry::default(); 64];
    let n = readdir(target, &mut entries);
    if n < 0 {
        eprintln!("ls: cannot read directory '{}'", target);
        return 1;
    }

    let count = n as usize;
    if long_fmt {
        println!("total {}", count);
        let mut pbuf = [0u8; 192];
        for ent in &entries[..count] {
            let name = ent.name_str();
            if ent.is_dir != 0 {
                println!("drwxr-xr-x {:>8}  \x1b[1;34m{}/\x1b[0m", ent.size, name);
            } else {
                let full = join_path(target, name, &mut pbuf);
                if is_elf_file(full) {
                    println!("-rwxr-xr-x {:>8}  \x1b[1;32m{}\x1b[0m", ent.size, name);
                } else {
                    println!("-rw-r--r-- {:>8}  {}", ent.size, name);
                }
            }
        }
    } else {
        let mut pbuf = [0u8; 192];
        for (i, ent) in entries[..count].iter().enumerate() {
            if i > 0 && !one_per_line {
                print!("  ");
            }
            let name = ent.name_str();
            if ent.is_dir != 0 {
                if one_per_line {
                    println!("{}/", name);
                } else {
                    print!("\x1b[1;34m{}/\x1b[0m", name);
                }
            } else {
                let full = join_path(target, name, &mut pbuf);
                if one_per_line {
                    println!("{}", name);
                } else if is_elf_file(full) {
                    print!("\x1b[1;32m{}\x1b[0m", name);
                } else {
                    print!("{}", name);
                }
            }
        }
        if count > 0 && !one_per_line {
            println!();
        }
    }
    0
}
