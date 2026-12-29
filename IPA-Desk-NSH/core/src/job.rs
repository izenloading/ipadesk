//! One running task: what it is doing now, and whether the user stopped it.
use crate::{Kind, Outcome};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Stage {
    #[default]
    Working,
    /// How many releases the store was asked about.
    Metadata(u32),
    /// Bytes so far; the store does not tell the total.
    Downloading(u64),
    Verifying,
    CheckingDevice,
    /// The package is being copied to the device.
    Copying,
    /// Percent, once the device reports one. Cannot be stopped any more.
    Installing(Option<u8>),
    Confirming,
}

#[derive(Default)]
struct State {
    cancelled: AtomicBool,
    asked: AtomicU32,
    stage: Mutex<Stage>,
}

#[derive(Clone, Default)]
pub struct Job(Arc<State>);

impl Job {
    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Relaxed)
    }

    pub fn stage(&self) -> Stage {
        *self.0.stage.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn set(&self, stage: Stage) {
        *self.0.stage.lock().unwrap_or_else(|e| e.into_inner()) = stage;
    }

    pub(crate) fn ask(&self) {
        let asked = self.0.asked.fetch_add(1, Ordering::Relaxed);
        self.set(Stage::Metadata(asked + 1));
    }

    /// Stops here when the user asked to.
    pub(crate) fn check(&self) -> Outcome<()> {
        if self.cancelled() { Err(Kind::Cancelled.into()) } else { Ok(()) }
    }
}
