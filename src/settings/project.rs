use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};

use crate::workbench::rail::RailLayout;

// Only presentation state belongs in a worktree. Never load commit selections,
// message history, commands or Git settings from a checked-out file.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ProjectState {
    pub rail: RailLayout,
    pub bookmarks: BTreeSet<String>,
    pub favorites: BTreeSet<String>,
    #[serde(skip)]
    pub local: bool,
}

impl ProjectState {
    pub fn open(
        &mut self,
        root: &Path,
        checked: &Result<(), bushlark_core::CommandError>,
        pending: bool,
    ) -> io::Result<()> {
        self.local = false;
        if let Err(error) = checked {
            return Err(io::Error::other(error.to_string()));
        }
        let dir = root.join(".bushlark");
        match fs::create_dir(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        check_directory(&dir)?;
        let file = dir.join("workspace.json");
        let existing = match fs::symlink_metadata(&file) {
            Ok(_) => {
                check_file(&file)?;
                Some(serde_json::from_slice(&fs::read(&file)?)?)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let ignore = dir.join(".gitignore");
        match fs::File::create_new(&ignore) {
            Ok(mut file) => file.write_all(bushlark_core::PROJECT_EXCLUDES)?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => check_file(&ignore)?,
            Err(e) => return Err(e),
        }
        if let Some(existing) = existing {
            if !pending {
                *self = existing;
            }
        } else {
            let mut file = fs::File::create_new(&file)?;
            file.write_all(&serde_json::to_vec_pretty(self)?)?;
        }
        self.local = true;
        Ok(())
    }

    pub fn write(&self, root: &Path) -> io::Result<()> {
        let dir = root.join(".bushlark");
        check_directory(&dir)?;
        check_file(&dir.join(".gitignore"))?;
        let target = dir.join("workspace.json");
        if target.try_exists()? || target.is_symlink() {
            check_file(&target)?;
        }
        let temporary = dir.join(format!("workspace-{}.tmp", std::process::id()));
        let mut file = fs::File::create_new(&temporary)?;
        let result = file
            .write_all(&serde_json::to_vec_pretty(self)?)
            .and_then(|()| fs::rename(&temporary, target));
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }
}

fn check_directory(path: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.is_dir() {
        return Err(io::Error::other(
            "Expected a project configuration directory",
        ));
    }
    Ok(())
}

fn check_file(path: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::Error::other(format!(
            "Expected a regular file at {}",
            path.display()
        )));
    }
    Ok(())
}
