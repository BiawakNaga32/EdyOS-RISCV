#![no_std]
#![no_main]

use ulib::*;

entry!(main);

fn main(_args: &[&str]) -> i32 {
    // ANSI: erase display + scrollback + cursor home
    print!("\x1b[2J\x1b[3J\x1b[H");
    0
}