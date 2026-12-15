use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let workspace_root = manifest_dir.parent().unwrap();
    let kernel_linker = manifest_dir.join("linker.ld");

    println!("cargo:rustc-link-arg=-T{}", kernel_linker.display());
    println!("cargo:rerun-if-changed={}", kernel_linker.display());

    let user_dir = workspace_root.join("user");
    let user_manifest = user_dir.join("Cargo.toml");
    let user_target_dir = workspace_root.join("target").join("user-build");

    println!("cargo:rerun-if-changed={}", user_manifest.display());
    println!("cargo:rerun-if-changed={}", user_dir.join("linker.ld").display());
    println!("cargo:rerun-if-changed={}", user_dir.join("build.rs").display());
    watch_dir(&user_dir.join("src"));

    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let status = Command::new(&cargo)
        .args([
            "build",
            "--release",
            "--manifest-path",
            user_manifest.to_str().unwrap(),
            "--target",
            "riscv64gc-unknown-none-elf",
            "--target-dir",
            user_target_dir.to_str().unwrap(),
        ])
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTFLAGS")
        .status()
        .expect("failed to invoke cargo for user coreutils");

    assert!(status.success(), "failed to build user coreutils");

    let bin_out_dir = user_target_dir
        .join("riscv64gc-unknown-none-elf")
        .join("release");

    let mut bins: Vec<(String, PathBuf)> = Vec::new();
    let bin_src_dir = user_dir.join("src").join("bin");
    if let Ok(entries) = fs::read_dir(&bin_src_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("rs") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    let elf_path = bin_out_dir.join(stem);
                    assert!(
                        elf_path.exists(),
                        "expected built user ELF at {}",
                        elf_path.display()
                    );
                    bins.push((stem.to_string(), elf_path));
                }
            }
        }
    }
    bins.sort_by(|a, b| a.0.cmp(&b.0));

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let mut generated = String::from("pub static INIT_BINS: &[(&str, &[u8])] = &[\n");
    for (name, elf_path) in &bins {
        let escaped_path = elf_path.to_str().unwrap().replace('\\', "/");
        generated.push_str(&format!(
            "    ({:?}, include_bytes!({:?})),\n",
            name, escaped_path
        ));
    }
    generated.push_str("];\n");

    fs::write(out_dir.join("initramfs.rs"), generated).expect("failed to write initramfs.rs");
}

fn watch_dir(dir: &Path) {
    println!("cargo:rerun-if-changed={}", dir.display());
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                watch_dir(&path);
            } else {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
}
