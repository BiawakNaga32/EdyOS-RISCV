#![no_std]
#![no_main]

use ulib::*;

entry!(main);

fn main(_args: &[&str]) -> i32 {
    shutdown();
}
