use std::{
    fs::{self, File, TryLockError},
    io,
};

use crate::RunnerHome;

#[derive(Debug, thiserror::Error)]
pub enum LockError {
    #[error("another runnerpad command is changing the runners")]
    Busy,
    #[error("could not lock the runner folder")]
    Failed(#[from] io::Error),
}

#[derive(Debug)]
#[must_use = "the lock is released when this value is dropped"]
pub struct HomeLock(#[expect(dead_code, reason = "held only to keep the lock")] File);

impl RunnerHome {
    pub fn lock(&self) -> Result<HomeLock, LockError> {
        fs::create_dir_all(self.path())?;
        let file = File::create(self.path().join(".lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(HomeLock(file)),
            Err(TryLockError::WouldBlock) => Err(LockError::Busy),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }
}
