use std::{
    io::{self, Write},
    process,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

const INTERRUPTED: i32 = 130;

static UNFINISHED_STEPS: AtomicUsize = AtomicUsize::new(0);
static IS_INTERRUPTED: AtomicBool = AtomicBool::new(false);
static BEFORE_EXIT: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

pub fn on_interrupt(before_exit: impl Fn() + Send + Sync + 'static) {
    if BEFORE_EXIT.set(Box::new(before_exit)).is_ok() {
        let _ = ctrlc::set_handler(interrupt);
    }
}

pub fn ignore_interrupts() {
    let _ = ctrlc::set_handler(|| ());
}

#[derive(Debug)]
pub struct UnfinishedStep(());

impl UnfinishedStep {
    #[must_use]
    pub fn begin() -> Self {
        UNFINISHED_STEPS.fetch_add(1, Ordering::SeqCst);
        Self(())
    }
}

impl Drop for UnfinishedStep {
    fn drop(&mut self) {
        let is_last = UNFINISHED_STEPS.fetch_sub(1, Ordering::SeqCst) == 1;
        if is_last && IS_INTERRUPTED.load(Ordering::SeqCst) {
            exit();
        }
    }
}

fn interrupt() {
    let is_first = !IS_INTERRUPTED.swap(true, Ordering::SeqCst);
    if is_first && UNFINISHED_STEPS.load(Ordering::SeqCst) > 0 {
        let _ = writeln!(
            io::stderr(),
            "\nStopping after this step. Press Ctrl-C again to stop right away."
        );
    } else {
        exit();
    }
}

fn exit() {
    if let Some(before_exit) = BEFORE_EXIT.get() {
        before_exit();
    }
    process::exit(INTERRUPTED);
}
