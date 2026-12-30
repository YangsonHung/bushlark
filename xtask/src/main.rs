mod native;
mod notices;
mod package;

use std::{
    env,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};

const USAGE: &str = "Usage: cargo xtask <package-macos | verify-native>";

fn main() -> Result<()> {
    let mut args = env::args();
    let program = PathBuf::from(args.next().unwrap_or_default());
    if program.ends_with(".git/hooks/pre-commit")
        || program.ends_with(".git/hooks/post-index-change")
    {
        return native::pause_git();
    }
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let target = match env::var_os("CARGO_TARGET_DIR") {
        Some(path) => env::current_dir()?.join(path),
        None => project.join("target"),
    };
    env::set_current_dir(project)?;
    match (args.next().as_deref(), args.next()) {
        (Some("package-macos"), None) => package::build(project, &target),
        (Some("verify-native"), None) => native::verify(project, &target),
        (None | Some("-h" | "--help"), None) => {
            println!("{USAGE}");
            Ok(())
        }
        _ => bail!("{USAGE}"),
    }
}

fn run(command: &mut Command) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("Run {command:?}"))?;
    ensure!(status.success(), "{command:?} failed with {status}");
    Ok(())
}

fn output(command: &mut Command) -> Result<String> {
    let out = command
        .output()
        .with_context(|| format!("Run {command:?}"))?;
    ensure!(
        out.status.success(),
        "{command:?} failed with {}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(String::from_utf8(out.stdout)?)
}

fn wait_until(child: &mut Child, deadline: Instant) -> Result<()> {
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "Bushlark exited with {status}");
            return Ok(());
        }
        if Instant::now() >= deadline {
            child.kill()?;
            child.wait()?;
            bail!("Timed out waiting for Bushlark to exit");
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn sha256(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("Read {}", path.display()))?;
    let mut hash = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(&mut hash, "{byte:02x}")?;
    }
    Ok(hash)
}
