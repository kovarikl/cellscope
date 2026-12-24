//! Ending early on Ctrl-C.

use std::io;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::flag;

/// Exit status of a command that was ended early: 128 plus SIGINT, as shells
/// report it.
pub(crate) const EXIT_STATUS: u8 = 130;

/// A flag that is set by the first Ctrl-C (or SIGTERM). The second one ends the
/// process at once.
pub(crate) fn flag() -> io::Result<Arc<AtomicBool>> {
    let interrupted = Arc::new(AtomicBool::new(false));
    for signal in [SIGINT, SIGTERM] {
        // In this order: the first signal finds the flag still unset.
        flag::register_conditional_shutdown(
            signal,
            i32::from(EXIT_STATUS),
            Arc::clone(&interrupted),
        )?;
        flag::register(signal, Arc::clone(&interrupted))?;
    }
    Ok(interrupted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    #[test]
    fn a_signal_sets_the_flag_instead_of_ending_the_process() {
        let interrupted = flag().unwrap();
        assert!(!interrupted.load(Ordering::SeqCst));
        signal_hook::low_level::raise(SIGINT).unwrap();
        assert!(interrupted.load(Ordering::SeqCst));
    }
}
