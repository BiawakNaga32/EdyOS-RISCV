#![no_std]
#![no_main]

use ulib::*;

entry!(main);

const MAX_LINE: usize = 256;
const MAX_TOKENS: usize = 32;
const MAX_STAGES: usize = 4;

struct CommandStage<'a> {
    args: [&'a str; MAX_TOKENS],
    argc: usize,
    stdin_file: Option<&'a str>,
    stdout_file: Option<&'a str>,
    stdout_append: bool,
}

impl<'a> CommandStage<'a> {
    fn empty() -> Self {
        Self {
            args: [""; MAX_TOKENS],
            argc: 0,
            stdin_file: None,
            stdout_file: None,
            stdout_append: false,
        }
    }
}

fn print_motd() {
    let fd = open("/etc/motd", O_RDONLY);
    if fd >= 0 {
        let mut buf = [0u8; 256];
        loop {
            let n = read(fd as usize, &mut buf);
            if n <= 0 {
                break;
            }
            write(STDOUT, &buf[..n as usize]);
        }
        close(fd as usize);
        println!();
    }
}

fn print_help() {
    println!("EdyOS Unix Shell (sh) - Built-ins & Coreutils:");
    println!("  Coreutils : ls [-l|-1] [path], cat [file], echo [-n] [text], clear (cls), home");
    println!("  System    : meminfo, run [-v|-i] <elf>, shutdown");
    println!("  Built-ins : cd [dir], help, exit [code]");
    println!("  Demos     : memhog, run /apps/semtest [race|mutex|prodcons|all]");
    println!("  Operators : cmd1 | cmd2 (pipe), > file, >> file, < file, cmd & (bg)");
}

fn print_prompt() {
    let mut cwd_buf = [0u8; 128];
    let n = getcwd(&mut cwd_buf);
    let cwd = if n > 0 {
        core::str::from_utf8(&cwd_buf[..n as usize]).unwrap_or("/")
    } else {
        "/"
    };
    print!("\x1b[1;32medyos\x1b[0m:\x1b[1;34m{}\x1b[0m$ ", cwd);
}

fn reap_background_jobs() {
    loop {
        let pid = waitpid(-2);
        if pid <= 0 {
            break;
        }
        println!("[bg] process {} exited", pid);
    }
}

/// Read a line interactively from STDIN with backspace/echo support.
/// Returns `None` on Ctrl+D with empty line (EOF).
fn read_line(buf: &mut [u8; MAX_LINE]) -> Option<usize> {
    let mut len = 0usize;
    let mut ch = [0u8; 1];
    loop {
        let n = read(STDIN, &mut ch);
        if n <= 0 {
            return if len > 0 { Some(len) } else { None };
        }
        let b = ch[0];
        match b {
            b'\r' | b'\n' => {
                write(STDOUT, b"\n");
                return Some(len);
            }
            0x08 | 0x7f => {
                // Backspace / DEL
                if len > 0 {
                    len -= 1;
                    write(STDOUT, b"\x08 \x08");
                }
            }
            0x03 => {
                // Ctrl+C
                write(STDOUT, b"^C\n");
                return Some(0);
            }
            0x04 => {
                // Ctrl+D
                if len == 0 {
                    write(STDOUT, b"\n");
                    return None;
                }
            }
            0x20..=0x7e => {
                if len + 1 < MAX_LINE {
                    buf[len] = b;
                    len += 1;
                    write(STDOUT, &[b]);
                }
            }
            _ => {}
        }
    }
}

/// Tokenize a command line into slices inside `storage`, handling quotes and operators (`|`, `>`, `>>`, `<`, `&`).
fn tokenize<'a>(line: &str, storage: &'a mut [u8; 512], out: &mut [&'a str; MAX_TOKENS]) -> usize {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut pos = 0;
    let mut count = 0;

    // Collect (start, len) ranges in storage first so we can safely slice storage immutably afterwards.
    let mut ranges = [(0usize, 0usize); MAX_TOKENS];

    while i < bytes.len() && count < MAX_TOKENS {
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }

        // Single/double char shell operators
        let b = bytes[i];
        if b == b'|' || b == b'<' || b == b'&' {
            if pos < storage.len() {
                storage[pos] = b;
                ranges[count] = (pos, 1);
                pos += 1;
                count += 1;
            }
            i += 1;
            continue;
        }
        if b == b'>' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'>' {
                if pos + 2 <= storage.len() {
                    storage[pos] = b'>';
                    storage[pos + 1] = b'>';
                    ranges[count] = (pos, 2);
                    pos += 2;
                    count += 1;
                }
                i += 2;
            } else {
                if pos < storage.len() {
                    storage[pos] = b'>';
                    ranges[count] = (pos, 1);
                    pos += 1;
                    count += 1;
                }
                i += 1;
            }
            continue;
        }

        // Word token (supporting single & double quotes)
        let start = pos;
        while i < bytes.len() {
            let c = bytes[i];
            if c == b' ' || c == b'\t' || c == b'|' || c == b'>' || c == b'<' || c == b'&' {
                break;
            }
            if c == b'"' || c == b'\'' {
                let quote = c;
                i += 1;
                while i < bytes.len() && bytes[i] != quote {
                    if pos < storage.len() {
                        storage[pos] = bytes[i];
                        pos += 1;
                    }
                    i += 1;
                }
                if i < bytes.len() && bytes[i] == quote {
                    i += 1;
                }
            } else {
                if pos < storage.len() {
                    storage[pos] = c;
                    pos += 1;
                }
                i += 1;
            }
        }
        ranges[count] = (start, pos - start);
        count += 1;
    }

    for k in 0..count {
        let (s, l) = ranges[k];
        out[k] = core::str::from_utf8(&storage[s..s + l]).unwrap_or("");
    }
    count
}

fn resolve_cmd_path<'a>(cmd: &str, buf: &'a mut [u8; 128]) -> &'a str {
    if cmd.contains('/') {
        let b = cmd.as_bytes();
        let n = b.len().min(buf.len());
        buf[..n].copy_from_slice(&b[..n]);
        core::str::from_utf8(&buf[..n]).unwrap_or("")
    } else {
        let prefix = b"/bin/";
        let cb = cmd.as_bytes();
        let total = (prefix.len() + cb.len()).min(buf.len());
        buf[..prefix.len()].copy_from_slice(prefix);
        let rem = total - prefix.len();
        buf[prefix.len()..total].copy_from_slice(&cb[..rem]);
        core::str::from_utf8(&buf[..total]).unwrap_or("")
    }
}

fn execute_line(line: &str) -> Option<i32> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }

    let mut storage = [0u8; 512];
    let mut tokens = [""; MAX_TOKENS];
    let mut ntok = tokenize(trimmed, &mut storage, &mut tokens);
    if ntok == 0 {
        return None;
    }

    // Check trailing `&` for background execution
    let mut background = false;
    if tokens[ntok - 1] == "&" {
        background = true;
        ntok -= 1;
        if ntok == 0 {
            return None;
        }
    }

    // Split tokens into pipeline stages
    let mut stages = [
        CommandStage::empty(),
        CommandStage::empty(),
        CommandStage::empty(),
        CommandStage::empty(),
    ];
    let mut nstages = 0usize;
    let mut i = 0;

    while i < ntok && nstages < MAX_STAGES {
        let stage = &mut stages[nstages];
        while i < ntok && tokens[i] != "|" {
            match tokens[i] {
                ">" | ">>" => {
                    let append = tokens[i] == ">>";
                    i += 1;
                    if i >= ntok {
                        eprintln!("sh: syntax error: expected filename after redirection");
                        return None;
                    }
                    stage.stdout_file = Some(tokens[i]);
                    stage.stdout_append = append;
                }
                "<" => {
                    i += 1;
                    if i >= ntok {
                        eprintln!("sh: syntax error: expected filename after '<'");
                        return None;
                    }
                    stage.stdin_file = Some(tokens[i]);
                }
                tok => {
                    if stage.argc < MAX_TOKENS {
                        stage.args[stage.argc] = tok;
                        stage.argc += 1;
                    }
                }
            }
            i += 1;
        }
        if stage.argc == 0 {
            eprintln!("sh: syntax error: empty command stage");
            return None;
        }
        nstages += 1;
        if i < ntok && tokens[i] == "|" {
            i += 1;
        }
    }

    // Handle shell built-ins (single stage only)
    if nstages == 1 && !background {
        let cmd = stages[0].args[0];
        let argc = stages[0].argc;
        match cmd {
            "cd" => {
                let target = if argc > 1 { stages[0].args[1] } else { "/" };
                if chdir(target) < 0 {
                    eprintln!("cd: no such directory: {}", target);
                }
                return None;
            }
            "help" => {
                print_help();
                return None;
            }
            "exit" => {
                let code = if argc > 1 {
                    parse_usize(stages[0].args[1]).unwrap_or(0) as i32
                } else {
                    0
                };
                return Some(code);
            }
            _ => {}
        }
    }

    // Create pipes between adjacent stages
    let mut pipes = [[0i32; 2]; MAX_STAGES];
    for p in 0..nstages.saturating_sub(1) {
        if pipe(&mut pipes[p]) < 0 {
            eprintln!("sh: failed to create pipe");
            for k in 0..p {
                close(pipes[k][0] as usize);
                close(pipes[k][1] as usize);
            }
            return None;
        }
    }

    let mut pids = [-1isize; MAX_STAGES];
    let mut spawned = 0usize;

    for s in 0..nstages {
        let stage = &stages[s];
        let mut in_fd: isize = if s > 0 { pipes[s - 1][0] as isize } else { -1 };
        let mut out_fd: isize = if s + 1 < nstages {
            pipes[s][1] as isize
        } else {
            -1
        };

        let mut opened_in: Option<usize> = None;
        let mut opened_out: Option<usize> = None;

        if let Some(path) = stage.stdin_file {
            let fd = open(path, O_RDONLY);
            if fd < 0 {
                eprintln!("sh: cannot open '{}'", path);
                break;
            }
            in_fd = fd;
            opened_in = Some(fd as usize);
        }

        if let Some(path) = stage.stdout_file {
            let flags = if stage.stdout_append {
                O_WRONLY | O_CREAT | O_APPEND
            } else {
                O_WRONLY | O_CREAT | O_TRUNC
            };
            let fd = open(path, flags);
            if fd < 0 {
                eprintln!("sh: cannot open '{}' for writing", path);
                if let Some(f) = opened_in {
                    close(f);
                }
                break;
            }
            out_fd = fd;
            opened_out = Some(fd as usize);
        }

        let mut path_buf = [0u8; 128];
        let bin_path = resolve_cmd_path(stage.args[0], &mut path_buf);
        let pid = spawn(bin_path, &stage.args[..stage.argc], in_fd, out_fd);

        if let Some(f) = opened_in {
            close(f);
        }
        if let Some(f) = opened_out {
            close(f);
        }

        if pid < 0 {
            eprintln!("sh: command not found: {}", stage.args[0]);
            break;
        }
        pids[spawned] = pid;
        spawned += 1;
    }

    // Close all pipe ends in the shell so children see EOF cleanly
    for p in 0..nstages.saturating_sub(1) {
        close(pipes[p][0] as usize);
        close(pipes[p][1] as usize);
    }

    if background {
        if spawned > 0 {
            println!("[bg] started pid {}", pids[spawned - 1]);
        }
    } else {
        for k in 0..spawned {
            waitpid(pids[k]);
        }
    }

    None
}

fn main(args: &[&str]) -> i32 {
    // Support `sh -c "<command>"` for non-interactive one-shot execution
    if args.len() >= 3 && args[1] == "-c" {
        if let Some(code) = execute_line(args[2]) {
            return code;
        }
        return 0;
    }

    print_motd();
    let mut line_buf = [0u8; MAX_LINE];

    loop {
        reap_background_jobs();
        print_prompt();
        let Some(len) = read_line(&mut line_buf) else {
            return 0;
        };
        let line = core::str::from_utf8(&line_buf[..len]).unwrap_or("");
        if let Some(exit_code) = execute_line(line) {
            return exit_code;
        }
    }
}
