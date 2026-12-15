use core::arch::global_asm;

use crate::clint;
use crate::csr;
use crate::power;
use crate::proc::{scheduler, terminate_slot, ProcState, TrapFrame, PROC_TABLE};
use crate::syscall;

const CAUSE_INTERRUPT_BIT: u64 = 1 << 63;
const CAUSE_MTIMER_INTERRUPT: u64 = CAUSE_INTERRUPT_BIT | 7;
const CAUSE_ECALL_FROM_U: u64 = 8;

global_asm!(
    ".section .text",
    ".balign 4",
    ".global _trap_entry",
    "_trap_entry:",
    "    csrrw t6, mscratch, t6",
    "    beqz t6, _kernel_trap",
    "    sd x1,    8(t6)",
    "    sd x2,   16(t6)",
    "    sd x3,   24(t6)",
    "    sd x4,   32(t6)",
    "    sd x5,   40(t6)",
    "    sd x6,   48(t6)",
    "    sd x7,   56(t6)",
    "    sd x8,   64(t6)",
    "    sd x9,   72(t6)",
    "    sd x10,  80(t6)",
    "    sd x11,  88(t6)",
    "    sd x12,  96(t6)",
    "    sd x13, 104(t6)",
    "    sd x14, 112(t6)",
    "    sd x15, 120(t6)",
    "    sd x16, 128(t6)",
    "    sd x17, 136(t6)",
    "    sd x18, 144(t6)",
    "    sd x19, 152(t6)",
    "    sd x20, 160(t6)",
    "    sd x21, 168(t6)",
    "    sd x22, 176(t6)",
    "    sd x23, 184(t6)",
    "    sd x24, 192(t6)",
    "    sd x25, 200(t6)",
    "    sd x26, 208(t6)",
    "    sd x27, 216(t6)",
    "    sd x28, 224(t6)",
    "    sd x29, 232(t6)",
    "    sd x30, 240(t6)",
    "    csrr t0, mscratch",
    "    sd t0,  248(t6)",
    "    csrw mscratch, zero",
    "    csrr t0, mepc",
    "    sd t0,  256(t6)",
    "    mv a0, t6",
    "    la sp, boot_stack_top",
    "    call trap_handler",
    "",
    "_kernel_trap:",
    "    la sp, ktrap_stack_top",
    "    call kernel_trap_panic",
    "",
    ".global _trap_return",
    "_trap_return:",
    "    ld t0, 264(a0)",
    "    csrw satp, t0",
    "    sfence.vma zero, zero",
    "    ld t0, 256(a0)",
    "    csrw mepc, t0",
    "    csrw mscratch, a0",
    "    mv t6, a0",
    "    ld x1,    8(t6)",
    "    ld x2,   16(t6)",
    "    ld x3,   24(t6)",
    "    ld x4,   32(t6)",
    "    ld x5,   40(t6)",
    "    ld x6,   48(t6)",
    "    ld x7,   56(t6)",
    "    ld x8,   64(t6)",
    "    ld x9,   72(t6)",
    "    ld x10,  80(t6)",
    "    ld x11,  88(t6)",
    "    ld x12,  96(t6)",
    "    ld x13, 104(t6)",
    "    ld x14, 112(t6)",
    "    ld x15, 120(t6)",
    "    ld x16, 128(t6)",
    "    ld x17, 136(t6)",
    "    ld x18, 144(t6)",
    "    ld x19, 152(t6)",
    "    ld x20, 160(t6)",
    "    ld x21, 168(t6)",
    "    ld x22, 176(t6)",
    "    ld x23, 184(t6)",
    "    ld x24, 192(t6)",
    "    ld x25, 200(t6)",
    "    ld x26, 208(t6)",
    "    ld x27, 216(t6)",
    "    ld x28, 224(t6)",
    "    ld x29, 232(t6)",
    "    ld x30, 240(t6)",
    "    ld x31, 248(t6)",
    "    mret",
);

extern "C" {
    fn _trap_entry();
    pub fn _trap_return(tf: *const TrapFrame) -> !;
}

pub fn init() {
    csr::write_mscratch(0);
    csr::write_mtvec(_trap_entry as *const () as u64);
}

#[no_mangle]
extern "C" fn kernel_trap_panic() -> ! {
    crate::println!(
        "\n[KERNEL TRAP] mcause={:#x}, mepc={:#x}, mtval={:#x}",
        csr::read_mcause(),
        csr::read_mepc(),
        csr::read_mtval()
    );
    power::shutdown();
}

#[no_mangle]
extern "C" fn trap_handler(_tf: *mut TrapFrame) -> ! {
    let mcause = csr::read_mcause();
    let mepc = csr::read_mepc();
    let mtval = csr::read_mtval();

    if mcause == CAUSE_ECALL_FROM_U {
        syscall::handle_syscall();
    } else if mcause == CAUSE_MTIMER_INTERRUPT {
        clint::schedule_next_tick();
        let table = PROC_TABLE.get_mut();
        if let Some(slot) = table.current {
            if let Some(p) = table.procs[slot].as_mut() {
                if p.state == ProcState::Running {
                    p.state = ProcState::Ready;
                }
            }
        }
    } else {
        // User-mode exception (page fault, illegal instruction, access fault, etc.)
        let cur_slot = PROC_TABLE.get().current;
        if let Some(slot) = cur_slot {
            let (pid, name) = {
                let table = PROC_TABLE.get();
                let p = table.procs[slot].as_ref().unwrap();
                (p.pid, p.name.clone())
            };
            crate::println!(
                "\n[trap] Process '{}' (pid {}) faulted: mcause={:#x}, epc={:#x}, tval={:#x}",
                name,
                pid,
                mcause,
                mepc,
                mtval
            );
            terminate_slot(slot, -11);
        } else {
            kernel_trap_panic();
        }
    }

    scheduler::schedule();
}
