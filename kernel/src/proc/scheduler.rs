use crate::clint;
use crate::csr;
use crate::power;
use crate::proc::trap::_trap_return;
use crate::proc::{BlockReason, ProcState, MAX_PROCS, PROC_TABLE};
use crate::uart;

/// Wake any processes whose blocking condition (stdin or sleep timer) is now satisfied.
pub fn poll_wakeups() {
    let has_input = uart::has_rx();
    let now_ms = clint::uptime_ms();

    let table = PROC_TABLE.get_mut();
    for p in table.procs.iter_mut().flatten() {
        match p.state {
            ProcState::Blocked(BlockReason::Stdin) if has_input => {
                p.state = ProcState::Ready;
            }
            ProcState::Blocked(BlockReason::Sleep(wake_ms)) if now_ms >= wake_ms => {
                p.state = ProcState::Ready;
            }
            _ => {}
        }
    }
}

/// Preemptive round-robin scheduler. Never returns; jumps directly to the next U-mode process via `_trap_return`.
pub fn schedule() -> ! {
    loop {
        poll_wakeups();

        let next_tf = {
            let table = PROC_TABLE.get_mut();
            let mut chosen: Option<usize> = None;
            let mut any_alive = false;

            for step in 1..=MAX_PROCS {
                let idx = (table.last_scheduled + step) % MAX_PROCS;
                if let Some(p) = table.procs[idx].as_ref() {
                    if !matches!(p.state, ProcState::Zombie(_)) {
                        any_alive = true;
                    }
                    if p.state == ProcState::Ready && chosen.is_none() {
                        chosen = Some(idx);
                    }
                }
            }

            if !any_alive {
                crate::println!("\n[EdyOS] All processes exited.");
                power::shutdown();
            }

            if let Some(idx) = chosen {
                table.current = Some(idx);
                table.last_scheduled = idx;
                let proc = table.procs[idx].as_mut().unwrap();
                proc.state = ProcState::Running;
                Some(proc.tf_ptr())
            } else {
                table.current = None;
                None
            }
        };

        if let Some(tf_ptr) = next_tf {
            // Prepare M-mode CSRs for mret -> U-mode
            let mut mstatus = csr::read_mstatus();
            mstatus &= !csr::MSTATUS_MPP_MASK;
            mstatus |= csr::MSTATUS_MPP_USER | csr::MSTATUS_MPIE | csr::MSTATUS_FS_INITIAL;
            csr::write_mstatus(mstatus);

            // Enable machine timer interrupt for preemption while in U-mode
            csr::write_mie(csr::MIE_MTIE);
            clint::schedule_next_tick();

            unsafe {
                _trap_return(tf_ptr);
            }
        }

        // All alive processes are currently Blocked (waiting on stdin or sleep).
        // Arm a short 2ms timer and sleep with WFI until input or timer arrives.
        csr::write_mie(csr::MIE_MTIE);
        clint::set_mtimecmp(clint::mtime().wrapping_add(2 * clint::TICKS_PER_MS));
        unsafe {
            core::arch::asm!("wfi");
        }
        clint::schedule_next_tick();
    }
}
