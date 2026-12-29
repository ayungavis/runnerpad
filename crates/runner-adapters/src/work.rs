use std::{
    fs, io,
    path::{Path, PathBuf},
};

use runner::InstalledRunner;

use crate::{app::remove_folder, disk::folder_size};

const TRASH: &str = ".runnerpad-trash";

#[derive(Debug)]
pub struct WorkFolder(PathBuf);

impl WorkFolder {
    #[must_use]
    pub fn of(runner: &InstalledRunner) -> Self {
        Self(runner.folder.join("_work"))
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn size(&self) -> io::Result<u64> {
        folder_size(&self.0)
    }

    pub fn move_to_trash(&self) -> io::Result<()> {
        let trash = self.0.join(TRASH);
        fs::create_dir(&trash)?;
        for entry in fs::read_dir(&self.0)? {
            let entry = entry?;
            if entry.file_name() != TRASH {
                fs::rename(entry.path(), trash.join(entry.file_name()))?;
            }
        }
        Ok(())
    }

    pub fn empty_trash(&self) -> io::Result<()> {
        remove_folder(&self.0.join(TRASH))
    }
}
