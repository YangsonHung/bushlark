mod driver;
mod operations;
mod preferences;
mod windows;

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, ensure};
use driver::Driver;
pub(crate) use operations::pause_git;

pub(crate) fn verify(project: &Path, target: &Path) -> Result<()> {
    crate::run(
        Command::new("cargo")
            .args([
                "build",
                "--locked",
                "--features",
                "driver",
                "-p",
                "bushlark",
                "-j",
                "4",
            ])
            .env("CARGO_TARGET_DIR", target)
            .env("CARGO_PROFILE_DEV_DEBUG", "0")
            .env("CARGO_INCREMENTAL", "0"),
    )?;
    let temp = tempfile::Builder::new().prefix("bushlark-ui-").tempdir()?;
    let fixture = Fixture {
        root: temp.path().canonicalize()?,
        project: project.to_owned(),
        binary: target.join("debug/bushlark"),
    };

    preferences::changelist_drag(&fixture)?;
    preferences::change_list_scroll(&fixture)?;
    windows::launcher_round_trip(&fixture)?;
    windows::project_windows(&fixture)?;
    windows::project_trees(&fixture)?;
    windows::submodule_roots(&fixture)?;
    windows::locate_project_file(&fixture)?;
    windows::log_tab_selection(&fixture)?;
    windows::dock_tools(&fixture)?;
    preferences::appearance_preview(&fixture)?;
    preferences::staged_commit_during_preview(&fixture)?;
    preferences::tree_index_selection(&fixture)?;
    preferences::tree_folder_actions(&fixture)?;
    preferences::replacement_after_removal(&fixture)?;
    preferences::settings_errors(&fixture)?;
    preferences::filtered_rollback(&fixture)?;
    preferences::custom_appearance(&fixture)?;
    operations::partial_commit(&fixture)?;
    operations::follow_working_diff(&fixture)?;
    operations::conflicted_bulk_actions(&fixture)?;
    operations::recover(&fixture, "continue")?;
    operations::recover(&fixture, "abort")?;
    operations::stale_confirmation(&fixture)?;
    operations::overlapping_picks(&fixture)?;
    operations::merge_commit_mode(&fixture)?;
    operations::stale_pull(&fixture)?;
    operations::delayed_index_save(&fixture)?;
    operations::switch_during_commit(&fixture)?;
    operations::explicit_list(&fixture)?;
    operations::detached_discard(&fixture)?;
    temp.close()?;
    Ok(())
}

struct Fixture {
    root: PathBuf,
    project: PathBuf,
    binary: PathBuf,
}

impl Fixture {
    fn init(&self, name: &str) -> Result<PathBuf> {
        let path = self.root.join(name);
        fs::create_dir(&path)?;
        git(
            &path,
            &["init", "--quiet", "--template=", "--initial-branch=main"],
        )?;
        for (key, value) in [
            ("user.name", "Bushlark Fixture"),
            ("user.email", "fixture@example.invalid"),
            ("core.hooksPath", "/dev/null"),
            ("commit.gpgSign", "false"),
        ] {
            git(&path, &["config", key, value])?;
        }
        Ok(path)
    }

    fn open(&self, paths: &[&Path], settings: Option<&Path>) -> Result<Driver> {
        let mut cmd = Command::new(&self.binary);
        isolate_git(&mut cmd);
        cmd.current_dir(&self.root)
            .args(paths)
            .env("HOME", &self.root)
            .env("ZDOTDIR", &self.root)
            .env("SHELL", "/bin/sh")
            .env("ENV", "")
            .env(
                "BUSHLARK_TEST_HOME",
                settings.unwrap_or(&self.root.join("settings")),
            )
            .env("GPUI_KIT_DRIVER", "stdin")
            .env("GPUI_KIT_DRIVER_SIZE", "1220x740");
        Driver::start(cmd, paths.len().max(1))
    }
}

fn isolate_git(cmd: &mut Command) {
    cmd.env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_SEQUENCE_EDITOR", "/usr/bin/true")
        .env("GIT_EDITOR", "/usr/bin/true");
    for key in [
        "GIT_DIR",
        "GIT_COMMON_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
    ] {
        cmd.env_remove(key);
    }
}

fn path_str(path: &Path) -> &str {
    path.to_str().expect("UTF-8 fixture path")
}

fn git(repo: &Path, args: &[&str]) -> Result<String> {
    git_input(repo, args, &[])
}

fn git_input(repo: &Path, args: &[&str], input: &[u8]) -> Result<String> {
    let mut cmd = Command::new("/usr/bin/git");
    isolate_git(&mut cmd);
    let mut git = cmd
        .arg("-C")
        .arg(repo)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Start Git for test repository")?;
    if !input.is_empty() {
        git.stdin.as_mut().unwrap().write_all(input)?;
    }
    let output = git.wait_with_output()?;
    ensure!(
        output.status.success(),
        "git {args:?} in {} failed: {}",
        repo.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}
