# EdyOS-RISCV

Operating system from scratch untuk RISC-V 64-bit, berjalan di QEMU `virt`.

## Build & Run

```bash
rustup target add riscv64gc-unknown-none-elf
cargo run --release