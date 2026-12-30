//! The app's own data on this computer: where it is, how much it takes, and
//! the part that can go because the next scan makes it again.

use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::{Workbench, blocking, detail, path_text};

#[derive(Debug, Serialize)]
pub struct Storage {
    folder: String,
    bytes: u64,
    /// Of them, what [`Workbench::clear_cache`] frees.
    cache_bytes: u64,
}

fn size(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|entry| match entry.metadata() {
            Ok(info) if info.is_dir() => size(&entry.path()),
            Ok(info) => info.len(),
            Err(_) => 0,
        })
        .sum()
}

impl Workbench {
    /// What is free where the jobs are, and the folder of that disk. None
    /// when it does not say.
    pub fn free_space(&self) -> Option<(String, u64)> {
        let jobs = self.jobs_dir();
        let free = fs4::available_space(&jobs).ok()?;
        Some((path_text(dunce::simplified(&jobs)), free))
    }

    pub async fn storage(&self) -> Result<Storage, String> {
        let this = self.clone();
        blocking(move || {
            let data = &this.0.data;
            Ok(Storage {
                folder: path_text(dunce::simplified(data)),
                bytes: size(data),
                cache_bytes: size(&data.join(crate::SCANS))
                    + this
                        .spare_unpacked()
                        .iter()
                        .map(|pack| size(pack))
                        .sum::<u64>(),
            })
        })
        .await
    }

    pub async fn clear_cache(&self) -> Result<Storage, String> {
        let this = self.clone();
        blocking(move || {
            this.forget_unpacked();
            // No scan reads it now.
            let _gate = this.0.scanner.blocking_lock();
            match fs::remove_dir_all(this.0.data.join(crate::SCANS)) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(detail(error)),
                _ => Ok(()),
            }
        })
        .await?;
        self.storage().await
    }

    pub async fn open_data_folder(&self) -> Result<(), String> {
        let this = self.clone();
        blocking(move || this.0.shell.open_directory(&this.0.data)).await
    }
}
