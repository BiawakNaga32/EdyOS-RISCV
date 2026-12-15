# EdyOS-RISCV

Operating system Unix-like from scratch berbasis Rust (`#![no_std]`) untuk arsitektur **RISC-V 64-bit**, berjalan di emulator QEMU `virt` (lintas platform: macOS, Windows, Linux) tanpa dependency crate eksternal.

## Fitur Utama

1. **Sv39 Virtual Memory & U-mode Isolation**
   - Kernel berjalan di **M-mode** (`-bios none`), seluruh program user berjalan di **U-mode** dengan page table **Sv39** per-proses dan isolasi PMP.
   - Physical Page Frame Allocator (4 KiB) + Kernel Heap Allocator (`#[global_allocator]` 8 MiB).
2. **RAM Filesystem (RAMFS)**
   - Filesystem in-memory hierarkis (direktori & file), normalisasi path relatif/absolut (`.`, `..`), per-process working directory (`cwd`), file descriptor table, redirection (`>`, `>>`, `<`), dan kernel **Pipe** (`|`).
   - Saat boot otomatis me-mount coreutils ELF ke `/bin/`, aplikasi demo ke `/apps/`, beserta `/etc/motd`, `/readme.txt`, `/home/`, dan `/tmp/`.
3. **ELF64 RISC-V Loader**
   - Mem-parse header ELF64 RISC-V (`ET_EXEC`, `EM_RISCV`), mengalokasikan & memetakan setiap segmen `PT_LOAD` dengan permission `R/W/X` + `PTE_U`, men-zero `.bss`, serta menyiapkan stack user (`argc`/`argv`).
   - Dapat dieksekusi langsung dari shell atau secara eksplisit lewat coreutil `run [-v|-i] <elf-path> [args...]`.
4. **Preemptive Multitasking & Blocking Kernel Semaphore**
   - Round-Robin Scheduler dengan preemption berbasis timer interrupt CLINT (`mtimecmp` 10 ms).
   - Named Kernel Semaphore (`sem_open`, `sem_wait`, `sem_post`, `sem_getval`, `sem_unlink`) dengan antrean tunggu FIFO yang benar-benar mem-block dan membangunkan proses.
   - Disertai demo multi-proses `/apps/semtest` (Race Condition vs Binary Mutex vs Producer-Consumer).
5. **User Space & Unix Coreutils**
   - Shell interaktif `/bin/sh` (`cd`, `help`, `exit`, piping `|`, redirection `>`, `>>`, `<`, background `&`).
   - Coreutils di `/bin/`:
     - `ls [-l | -1] [path]` — menampilkan isi direktori & ukuran file di RAMFS
     - `cat [file...]` — membaca dan menampilkan isi file (atau stdin)
     - `echo [-n] [text...]` — mencetak teks ke stdout (bisa di-redirect ke file RAMFS)
     - `run [-v | -i] <elf-path> [args...]` — memuat & menjalankan binary ELF64 RISC-V (dengan opsi `-v` verbose / `-i` inspect header & `PT_LOAD`)
     - `shutdown` — mematikan sistem & QEMU secara bersih

## Struktur Proyek

```text
EdyOS-RISCV/
├── .cargo/config.toml     # Target riscv64gc-unknown-none-elf & runner QEMU lintas platform
├── Cargo.toml             # Cargo workspace (kernel + user)
├── kernel/
│   ├── build.rs           # Otomatis compile seluruh user/ ELF & embed ke RAMFS
│   ├── linker.ld          # Memory layout kernel @ 0x8000_0000
│   └── src/
│       ├── main.rs        # Entry _start (.bss zeroing) & boot sequence
│       ├── uart.rs        # Driver UART NS16550A & RX ring buffer
│       ├── clint.rs       # Timer CLINT (mtime / mtimecmp)
│       ├── csr.rs         # Helper CSR RISC-V & setup PMP
│       ├── power.rs       # SiFive Test device (shutdown / reboot)
│       ├── elf.rs         # ELF64 RISC-V loader & argc/argv stack builder
│       ├── syscall.rs     # Dispatcher syscall Unix-like (ecall)
│       ├── mm/            # Frame allocator, kernel heap, Sv39 page table
│       ├── fs/            # RAMFS hierarkis & kernel pipe
│       ├── proc/          # Process table, trap asm, round-robin scheduler
│       └── sync/          # KernelCell & blocking Semaphore FIFO
└── user/
    ├── linker.ld          # Memory layout user ELF @ 0x0001_0000
    └── src/
        ├── lib.rs         # ulib: wrapper syscall, println!, entry! macro
        └── bin/
            ├── sh.rs        # /bin/sh
            ├── ls.rs        # /bin/ls
            ├── cat.rs       # /bin/cat
            ├── echo.rs      # /bin/echo
            ├── run.rs       # /bin/run
            ├── shutdown.rs  # /bin/shutdown
            ├── semtest.rs   # /apps/semtest (demo semaphore)
            └── semworker.rs # /apps/semworker (worker proses untuk semtest)
```

## Prasyarat & Cara Menjalankan

### 1. Install QEMU & Target Rust

**macOS (Homebrew):**
```bash
brew install qemu
rustup target add riscv64gc-unknown-none-elf
```

**Windows (pastikan folder QEMU ada di `PATH`):**
```powershell
winget install SoftwareFreedomConservancy.QEMU
rustup target add riscv64gc-unknown-none-elf
```

**Linux (Ubuntu/Debian):**
```bash
sudo apt install qemu-system-misc
rustup target add riscv64gc-unknown-none-elf
```

### 2. Build & Run

Cukup satu perintah dari root repository (otomatis mem-build seluruh ELF user-space lalu mem-boot kernel di QEMU):

```bash
cargo run --release
```

Untuk keluar dari OS secara bersih, ketik `shutdown` atau `exit` di shell (atau `Ctrl + A` lalu `X` untuk keluar paksa dari QEMU).

## Skenario Demo Fitur

```bash
# 1. Lihat isi RAMFS & coreutils
ls -l /
ls -l /bin
ls -l /apps

# 2. Baca & tulis file di RAMFS
cat /readme.txt
echo "Halo dari EdyOS RAMFS" > /tmp/catatan.txt
echo "Baris kedua" >> /tmp/catatan.txt
cat /tmp/catatan.txt

# 3. Demo ELF64 Loader via `run`
run -i /bin/ls
run -v /bin/echo Halo dari ELF64 Loader!

# 4. Demo Blocking Kernel Semaphore (Race Condition vs Mutex vs Producer-Consumer)
run -v /apps/semtest

# 5. Matikan OS
shutdown
```
