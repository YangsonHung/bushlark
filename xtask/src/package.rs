use std::{
    fs,
    io::Read,
    os::unix::fs::symlink,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use serde_json::json;
use url::Url;

use crate::{notices, output, run, sha256, wait_until};

const ID: &str = "com.yangsonhung.bushlark";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BUNDLE: &str = "Bushlark.app";

pub(crate) fn build(project: &Path, target: &Path) -> Result<()> {
    ensure!(
        cfg!(target_os = "macos"),
        "The macOS package must be built on macOS"
    );
    ensure!(
        VERSION
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.'),
        "Expected a numeric release version, got {VERSION}"
    );
    let root = target.join("macos");
    let app = root.join(BUNDLE);
    let release = root.join(VERSION);
    let dmg = format!("Bushlark_{VERSION}_aarch64.dmg");
    check_destinations(&app, &release, &dmg)?;

    run(Command::new("cargo")
        .args([
            "build",
            "--locked",
            "--release",
            "-p",
            "bushlark",
            "-j",
            "4",
        ])
        .env("CARGO_TARGET_DIR", target))?;

    fs::create_dir_all(&root)?;
    let temp = tempfile::Builder::new()
        .prefix(".package-")
        .tempdir_in(&root)?;
    let image = temp.path().join("image");
    let staged_app = image.join(BUNDLE);
    let staged_release = temp.path().join("release");
    fs::create_dir(&staged_release)?;
    assemble_app(project, &target.join("release/bushlark"), &staged_app)?;
    symlink("/Applications", image.join("Applications"))?;

    let disk = staged_release.join(&dmg);
    run(Command::new("/usr/bin/hdiutil")
        .args([
            "create",
            "-format",
            "UDZO",
            "-fs",
            "HFS+",
            "-volname",
            "Bushlark",
            "-srcfolder",
        ])
        .arg(&image)
        .arg(&disk))?;
    run(Command::new("/usr/bin/hdiutil").arg("verify").arg(&disk))?;
    let hash = sha256(&disk)?;
    fs::write(
        staged_release.join("SHA256SUMS"),
        format!("{hash}  {dmg}\n"),
    )?;
    let url = Url::from_file_path(release.join(&dmg))
        .map_err(|_| anyhow::anyhow!("Invalid DMG path: {}", release.display()))?;
    fs::write(staged_release.join("bushlark.rb"), cask(&url, &hash))?;

    check_destinations(&app, &release, &dmg)?;
    for (staged, destination) in [(&staged_app, &app), (&staged_release, &release)] {
        if destination.try_exists()? {
            fs::remove_dir_all(destination)?;
        }
        fs::rename(staged, destination)?;
    }
    temp.close()?;
    println!("macOS application ready at {}", app.display());
    println!("macOS package ready in {}", release.display());
    Ok(())
}

fn check_destinations(app: &Path, release: &Path, dmg: &str) -> Result<()> {
    for path in [app, release] {
        ensure!(
            !path.is_symlink(),
            "Refusing to replace a symlink: {}",
            path.display()
        );
    }
    if app.try_exists()? {
        let name = output(
            Command::new("/usr/bin/plutil")
                .args(["-extract", "CFBundleIdentifier", "raw", "-o", "-", "--"])
                .arg(app.join("Contents/Info.plist")),
        )?;
        ensure!(
            name.trim() == ID,
            "Unexpected application at {}",
            app.display()
        );
    }
    if release.try_exists()? {
        let expected = [dmg, "SHA256SUMS", "bushlark.rb"];
        for file in fs::read_dir(release)? {
            let file = file?;
            ensure!(
                file.file_type()?.is_file()
                    && expected.iter().any(|name| file.file_name() == *name),
                "Unexpected file in release directory: {}",
                file.path().display()
            );
        }
    }
    Ok(())
}

fn assemble_app(project: &Path, binary: &Path, app: &Path) -> Result<()> {
    let contents = app.join("Contents");
    let resources = contents.join("Resources");
    let licenses = resources.join("licenses");
    let executable = contents.join("MacOS/bushlark");
    fs::create_dir_all(contents.join("MacOS"))?;
    fs::create_dir_all(&licenses)?;
    fs::copy(binary, &executable)?;
    let arch = output(Command::new("/usr/bin/lipo").arg("-archs").arg(&executable))?;
    ensure!(
        arch.trim() == "arm64",
        "Expected an arm64 executable, found {}",
        arch.trim()
    );
    fs::copy(
        project.join("resources/icons/icon.icns"),
        resources.join("icon.icns"),
    )?;
    fs::copy(project.join("LICENSE"), licenses.join("bushlark.txt"))?;
    for name in [
        "vscode-icons.txt",
        "inter.txt",
        "jetbrains-mono.txt",
        "apache-2.0.txt",
        "mpl-2.0.txt",
    ] {
        fs::copy(
            project.join("resources/licenses").join(name),
            licenses.join(name),
        )?;
    }
    notices::write(project, &licenses)?;

    let info = json!({
        "CFBundleName": "Bushlark",
        "CFBundleDisplayName": "Bushlark",
        "CFBundleExecutable": "bushlark",
        "CFBundleIdentifier": ID,
        "CFBundleIconFile": "icon.icns",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": VERSION,
        "CFBundleVersion": VERSION,
        "CFBundleInfoDictionaryVersion": "6.0",
        "LSMinimumSystemVersion": "13.3",
        "NSHighResolutionCapable": true,
        "NSPrincipalClass": "NSApplication",
    });
    let plist = contents.join("Info.plist");
    fs::write(&plist, info.to_string())?;
    run(Command::new("/usr/bin/plutil")
        .args(["-convert", "xml1"])
        .arg(&plist))?;
    run(Command::new("/usr/bin/plutil").arg("-lint").arg(&plist))?;
    run(Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-"])
        .arg(app))?;
    run(Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(app))?;

    let mut startup = Command::new(&executable)
        .arg("--check-startup")
        .stdout(Stdio::piped())
        .spawn()
        .context("Start the signed app")?;
    wait_until(&mut startup, Instant::now() + Duration::from_secs(30))?;
    let mut message = String::new();
    startup
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut message)?;
    ensure!(
        message.trim() == format!("Bushlark {VERSION} ready"),
        "Unexpected response from the signed app: {message}"
    );
    Ok(())
}

fn cask(url: &Url, hash: &str) -> String {
    format!(
        r#"cask "bushlark" do
  version "{VERSION}"
  sha256 "{hash}"

  url "{url}"
  name "Bushlark"
  desc "Desktop Git client"
  homepage "https://github.com/YangsonHung/bushlark"

  depends_on arch: :arm64
  depends_on macos: :ventura

  app "Bushlark.app"
end
"#
    )
}
