#![no_std]
#![no_main]

use ulib::*;

entry!(main);

fn main(_args: &[&str]) -> i32 {
    print!("\x1b[0m\x1b[2J\x1b[3J\x1b[H");
    0
}