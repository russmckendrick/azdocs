//! Room for work that needs a deep stack.
//!
//! GPUI's background work runs on the system's shared threads. On macOS those
//! have about 512 KB of stack, and running out ends the whole app. Loading the
//! labels or laying out a PDF needs more than that.

/// The same as a program's main thread on macOS and Linux.
const STACK: usize = 8 * 1024 * 1024;

/// Runs `job` on a thread of its own and waits for it. Call it from background
/// work only, never from the window's thread.
pub(crate) fn deep<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> T {
    let worker = std::thread::Builder::new()
        .name("azdocs-work".to_owned())
        .stack_size(STACK)
        .spawn(job)
        .expect("the system can start one more thread");
    match worker.join() {
        Ok(result) => result,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A thread as small as the ones macOS runs background work on.
    pub(crate) fn on_a_system_thread<T: Send + 'static>(
        job: impl FnOnce() -> T + Send + 'static,
    ) -> T {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(job)
            .unwrap()
            .join()
            .unwrap()
    }

    #[test]
    fn unit_deep_work_has_room_when_the_system_thread_is_small() {
        fn dig(depth: usize) -> usize {
            let block = std::hint::black_box([depth; 512]);
            if depth == 0 {
                0
            } else {
                dig(depth - 1) + block[1] / depth
            }
        }
        assert_eq!(on_a_system_thread(|| deep(|| dig(500))), 500);
    }
}
