#![no_std]
#![no_main]

use core::fmt::Write;
use ulib::*;

entry!(main);

fn main(args: &[&str]) -> i32 {
    let mut no_newline = false;
    let mut start = 1;
    if args.len() > 1 && args[1] == "-n" {
        no_newline = true;
        start = 2;
    }

    let mut out = FdWriter::new(STDOUT);
    for (i, &arg) in args[start..].iter().enumerate() {
        if i > 0 {
            let _ = out.write_str(" ");
        }
        let _ = out.write_str(arg);
    }
    if !no_newline {
        let _ = out.write_str("\n");
    }
    out.flush();
    0
}
