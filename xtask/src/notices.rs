use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

use crate::{output, run, sha256};

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    workspace_members: Vec<String>,
    resolve: Resolve,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    version: String,
    source: Option<String>,
    manifest_path: PathBuf,
    targets: Vec<Target>,
    license: Option<String>,
    license_file: Option<PathBuf>,
    authors: Vec<String>,
}

#[derive(Deserialize)]
struct Target {
    kind: Vec<String>,
}

#[derive(Deserialize)]
struct Resolve {
    root: String,
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    id: String,
    deps: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    pkg: String,
    dep_kinds: Vec<DepKind>,
}

#[derive(Deserialize)]
struct DepKind {
    kind: Option<String>,
}

#[derive(Deserialize)]
struct Lockfile {
    package: Vec<LockedPackage>,
}

#[derive(Deserialize)]
struct LockedPackage {
    name: String,
    version: String,
    source: Option<String>,
    checksum: Option<String>,
}

fn runtime_crates(project: &Path) -> Result<Vec<Package>> {
    let json = output(Command::new("cargo").current_dir(project).args([
        "metadata",
        "--locked",
        "--offline",
        "--format-version",
        "1",
        "--filter-platform",
        "aarch64-apple-darwin",
    ]))?;
    let metadata: Metadata = serde_json::from_str(&json)?;
    let nodes: HashMap<_, _> = metadata
        .resolve
        .nodes
        .into_iter()
        .map(|node| (node.id, node.deps))
        .collect();
    let mut packages: HashMap<_, _> = metadata
        .packages
        .into_iter()
        .map(|pkg| (pkg.id.clone(), pkg))
        .collect();

    let mut pending = vec![metadata.resolve.root];
    let mut visited = HashSet::new();
    let mut crates = Vec::new();
    while let Some(id) = pending.pop() {
        if !visited.insert(id.clone()) {
            continue;
        }
        let pkg = packages
            .remove(&id)
            .with_context(|| format!("Missing Cargo package {id}"))?;
        if pkg
            .targets
            .iter()
            .any(|target| target.kind.iter().any(|kind| kind == "proc-macro"))
        {
            continue;
        }
        if !metadata.workspace_members.contains(&id) {
            crates.push(pkg);
        }
        for dep in nodes
            .get(&id)
            .with_context(|| format!("Missing Cargo node {id}"))?
        {
            if dep.dep_kinds.iter().any(|kind| kind.kind.is_none()) {
                pending.push(dep.pkg.clone());
            }
        }
    }
    crates.sort_by_cached_key(|pkg| {
        let underscores_first = pkg.name.to_ascii_lowercase().replace('_', ",");
        (underscores_first, pkg.version.clone())
    });
    Ok(crates)
}

fn license_files(
    pkg: &Package,
    dir: &Path,
    resources: &Path,
    overrides: &[String],
) -> Result<Vec<(PathBuf, String)>> {
    let mut files = Vec::new();
    if let Some(file) = &pkg.license_file {
        let path = dir.join(file);
        if path.try_exists()? {
            let name = path.strip_prefix(dir).unwrap_or(file).display().to_string();
            files.push((path, name));
        }
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let prefix = name.split(['.', '_', '-']).next().unwrap_or_default();
        if matches!(
            prefix.to_ascii_uppercase().as_str(),
            "LICENSE" | "LICENCE" | "COPYING" | "NOTICE" | "COPYRIGHT" | "UNLICENSE"
        ) && entry.file_type()?.is_file()
        {
            names.push(name);
        }
    }
    names.sort_by_key(|name| name.to_ascii_lowercase());
    for name in names {
        let path = dir.join(&name);
        if !files.iter().any(|(file, _)| file == &path) {
            files.push((path, name));
        }
    }
    for name in overrides {
        files.push((resources.join(name), name.clone()));
    }
    Ok(files)
}

fn write_mpl_archive(
    pkg: &Package,
    dir: &Path,
    lock: &Lockfile,
    download: Option<&str>,
    destination: &Path,
) -> Result<()> {
    let name = format!("{}-{}", pkg.name, pkg.version);
    let source = pkg.source.as_deref().unwrap_or_default();
    let parent = dir.parent().context("Missing crate parent directory")?;
    if !source.starts_with("registry+") && !source.starts_with("sparse+") {
        return run(Command::new("/usr/bin/tar")
            .args([
                "--disable-copyfile",
                "--no-acls",
                "--no-xattrs",
                "--no-fflags",
                "--uid",
                "0",
                "--gid",
                "0",
                "--uname",
                "root",
                "--gname",
                "wheel",
                "--exclude",
                ".cargo-ok",
                "-czf",
            ])
            .arg(destination)
            .arg("-C")
            .arg(parent)
            .arg(dir.file_name().context("Missing crate directory name")?));
    }

    let checksum = lock
        .package
        .iter()
        .find(|entry| {
            entry.name == pkg.name && entry.version == pkg.version && entry.source == pkg.source
        })
        .and_then(|entry| entry.checksum.as_deref())
        .with_context(|| format!("MPL source has no locked checksum: {name}"))?;
    let cache = parent
        .join("../../cache")
        .join(parent.file_name().context("Missing Cargo registry name")?)
        .join(format!("{name}.crate"));
    if cache.try_exists()? {
        fs::copy(&cache, destination)?;
    } else if let Some(url) = download {
        run(Command::new("/usr/bin/curl")
            .args([
                "--disable",
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--proto",
                "=https",
                "--connect-timeout",
                "10",
                "--max-time",
                "60",
                "--output",
            ])
            .arg(destination)
            .arg(url))?;
    } else {
        anyhow::bail!("Missing registry source archive: {}", cache.display());
    }
    ensure!(
        sha256(destination)? == checksum,
        "MPL source checksum differs from Cargo.lock: {name}"
    );
    Ok(())
}

fn write_attribution(notice: &mut String, pkg: &Package, dir: &Path) -> Result<()> {
    let mut authors = Vec::new();
    for author in &pkg.authors {
        let name = author
            .strip_suffix('>')
            .and_then(|s| s.rsplit_once(" <"))
            .filter(|(_, email)| !email.contains(['<', '>']))
            .map_or(author.as_str(), |(name, _)| name);
        authors.push(name);
    }
    if !authors.is_empty() {
        writeln!(notice, "\nAuthors in Cargo.toml: {}", authors.join(", "))?;
    }
    let vcs = dir.join(".cargo_vcs_info.json");
    if vcs.try_exists()? {
        let info: serde_json::Value = serde_json::from_slice(&fs::read(vcs)?)?;
        if let Some(revision) = info["git"]["sha1"].as_str() {
            writeln!(notice, "\nUpstream revision: `{revision}`")?;
        }
    }
    Ok(())
}

pub(crate) fn write(project: &Path, licenses: &Path) -> Result<()> {
    let resources = project.join("resources/licenses");
    let overrides: HashMap<String, Vec<String>> =
        serde_json::from_slice(&fs::read(resources.join("rust-license-overrides.json"))?)?;
    let crates = runtime_crates(project)?;
    let lock: Lockfile = toml::from_str(&fs::read_to_string(project.join("Cargo.lock"))?)?;
    let mut notice = String::from(
        "# Rust dependency notices

These notices cover normal dependencies in Bushlark's locked Cargo graph for Apple Silicon macOS.
Each MPL-2.0 dependency links to the corresponding source archive in this bundle.
Registry archives are distributed in their original form and verified against Cargo.lock.
See the [Mozilla Public License 2.0](mpl-2.0.txt).
",
    );

    fs::create_dir(licenses.join("mpl-source"))?;
    for pkg in crates {
        let name = format!("{}-{}", pkg.name, pkg.version);
        let dir = pkg
            .manifest_path
            .parent()
            .context("Missing crate directory")?;
        let license = pkg.license.as_deref().unwrap_or("Unspecified");
        let source = pkg.source.as_deref().unwrap_or("local path");
        let download = match source {
            "registry+https://github.com/rust-lang/crates.io-index"
            | "sparse+https://index.crates.io/" => Some(format!(
                "https://static.crates.io/crates/{}/{name}.crate",
                pkg.name
            )),
            _ => None,
        };

        writeln!(notice, "\n## {} {}", pkg.name, pkg.version)?;
        writeln!(notice, "\nSPDX: `{license}`")?;
        if let Some(url) = &download {
            writeln!(notice, "\nSource: <{url}>")?;
        } else {
            writeln!(notice, "\nSource: `{source}`")?;
        }
        if license.contains("MPL-2.0") {
            let archive = format!("mpl-source/{name}.tar.gz");
            write_mpl_archive(
                &pkg,
                dir,
                &lock,
                download.as_deref(),
                &licenses.join(&archive),
            )?;
            writeln!(notice, "\nCorresponding source: [`{archive}`]({archive})")?;
        }

        let extra = overrides.get(&format!("{}@{}", pkg.name, pkg.version));
        let files = license_files(
            &pkg,
            dir,
            &resources,
            extra.map(Vec::as_slice).unwrap_or_default(),
        )?;
        if extra.is_some() || files.is_empty() {
            write_attribution(&mut notice, &pkg, dir)?;
        }
        if files.is_empty() {
            ensure!(
                matches!(license, "MIT/Apache-2.0" | "MIT OR Apache-2.0"),
                "Missing license text for {name}. Source: {}",
                download.as_deref().unwrap_or(source)
            );
            writeln!(
                notice,
                "\nDistributed under the [Apache License 2.0](apache-2.0.txt)."
            )?;
        }
        for (path, filename) in files {
            let text =
                fs::read_to_string(&path).with_context(|| format!("Reading {}", path.display()))?;
            let mut fence = String::from("```");
            while text.contains(&fence) {
                fence.push('`');
            }
            writeln!(notice, "\n### `{filename}`\n\n{fence}")?;
            notice.push_str(&text);
            if !text.ends_with('\n') {
                notice.push('\n');
            }
            writeln!(notice, "{fence}")?;
        }
    }
    fs::write(licenses.join("rust-notices.md"), notice)?;
    Ok(())
}
