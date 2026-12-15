use core::fmt::{self, Write};
use core::ptr::{read_volatile, write_volatile};

use crate::sync::cell::KernelCell;

const UART0_BASE: usize = 0x1000_0000;
const REG_RBR: usize = 0;
const REG_THR: usize = 0;
const REG_IER: usize = 1;
const REG_FCR: usize = 2;
const REG_LCR: usize = 3;
const REG_LSR: usize = 5;

const LSR_RX_READY: u8 = 1 << 0;
const LSR_TX_IDLE: u8 = 1 << 5;

const RX_BUF_CAP: usize = 512;

struct RxBuffer {
    buf: [u8; RX_BUF_CAP],
    head: usize,
    tail: usize,
}

impl RxBuffer {
    const fn new() -> Self {
        Self {
            buf: [0; RX_BUF_CAP],
            head: 0,
            tail: 0,
        }
    }

    fn push(&mut self, b: u8) {
        let next = (self.head + 1) % RX_BUF_CAP;
        if next != self.tail {
            self.buf[self.head] = b;
            self.head = next;
        }
    }

    fn pop(&mut self) -> Option<u8> {
        if self.head == self.tail {
            None
        } else {
            let b = self.buf[self.tail];
            self.tail = (self.tail + 1) % RX_BUF_CAP;
            Some(b)
        }
    }

    fn is_empty(&self) -> bool {
        self.head == self.tail
    }
}

static RX_BUF: KernelCell<RxBuffer> = KernelCell::new(RxBuffer::new());

#[inline]
unsafe fn reg_write(offset: usize, val: u8) {
    write_volatile((UART0_BASE + offset) as *mut u8, val);
}

#[inline]
unsafe fn reg_read(offset: usize) -> u8 {
    read_volatile((UART0_BASE + offset) as *const u8)
}

pub fn init() {
    unsafe {
        reg_write(REG_IER, 0x00);
        reg_write(REG_LCR, 0x80); // DLAB = 1
        reg_write(REG_THR, 0x03); // divisor low (38.4k)
        reg_write(REG_IER, 0x00); // divisor high
        reg_write(REG_LCR, 0x03); // 8N1, DLAB = 0
        reg_write(REG_FCR, 0x07); // enable & clear FIFO
    }
}

pub fn put_byte(b: u8) {
    unsafe {
        while (reg_read(REG_LSR) & LSR_TX_IDLE) == 0 {
            core::hint::spin_loop();
        }
        reg_write(REG_THR, b);
    }
}

pub fn write_bytes(bytes: &[u8]) {
    for &b in bytes {
        if b == b'\n' {
            put_byte(b'\r');
        }
        put_byte(b);
    }
}

pub fn poll_rx() -> bool {
    let mut got_any = false;
    let rx = RX_BUF.get_mut();
    unsafe {
        while (reg_read(REG_LSR) & LSR_RX_READY) != 0 {
            let b = reg_read(REG_RBR);
            rx.push(b);
            got_any = true;
        }
    }
    got_any
}

pub fn pop_rx() -> Option<u8> {
    poll_rx();
    RX_BUF.get_mut().pop()
}

pub fn has_rx() -> bool {
    poll_rx();
    !RX_BUF.get().is_empty()
}

pub struct UartWriter;

impl Write for UartWriter {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        write_bytes(s.as_bytes());
        Ok(())
    }
}

pub fn _print(args: fmt::Arguments) {
    let _ = UartWriter.write_fmt(args);
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => ($crate::uart::_print(format_args!($($arg)*)));
}

#[macro_export]
macro_rules! println {
    () => ($crate::print!("\n"));
    ($($arg:tt)*) => ($crate::print!("{}\n", format_args!($($arg)*)));
}
