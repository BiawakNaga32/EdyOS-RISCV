pub mod pipe;
pub mod ramfs;

use alloc::format;

fn is_app_binary(name: &str) -> bool {
    matches!(name, "semtest" | "semworker")
}

pub fn init(init_bins: &[(&str, &[u8])]) {
    ramfs::init();

    let _ = ramfs::mkdir("/bin");
    let _ = ramfs::mkdir("/apps");
    let _ = ramfs::mkdir("/etc");
    let _ = ramfs::mkdir("/home");
    let _ = ramfs::mkdir("/tmp");

    for &(name, elf_bytes) in init_bins {
        let dir = if is_app_binary(name) { "/apps" } else { "/bin" };
        let path = format!("{}/{}", dir, name);
        ramfs::write_all(&path, elf_bytes).expect("failed to populate ELF in RAMFS");
    }

    let _ = ramfs::write_all(
        "/etc/motd",
        b"Welcome to EdyOS-RISCV (Unix-like OS on RISC-V 64-bit)\nType 'help', 'ls /bin', or 'run /apps/semtest' to get started.\n",
    );

    let _ = ramfs::write_all(
        "/readme.txt",
        b"EdyOS-RISCV v0.1.0\n\
          ==================\n\
          Core Features:\n\
          - Sv39 virtual memory isolation (M-mode kernel + U-mode user space)\n\
          - RAM Filesystem (RAMFS) with directories, files, redirection & pipes\n\
          - ELF64 RISC-V binary loader (/bin/* & /apps/*)\n\
          - Preemptive Round-Robin multitasking + blocking Kernel Semaphores\n\
          - Unix-style user-space coreutils: ls, cat, echo, run, shutdown (+ sh)\n\n\
          Quick demos:\n\
          1. ls -l /bin\n\
          2. echo hello from EdyOS > /tmp/hi.txt\n\
          3. cat /tmp/hi.txt\n\
          4. run -v /bin/echo Hello via ELF64 Loader!\n\
          5. run -v /apps/semtest\n\
          6. shutdown\n",
    );
}
