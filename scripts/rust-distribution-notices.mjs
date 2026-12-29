import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, dirname, join, relative, resolve } from "node:path";

const cratesIoSources = new Set([
  "registry+https://github.com/rust-lang/crates.io-index",
  "sparse+https://index.crates.io/",
]);
const rootLicenseName = /^(?:LICEN[CS]E|COPYING|NOTICE|COPYRIGHT|UNLICENSE)(?:$|[._-])/i;

function runtimeCrates(projectRoot) {
  const metadata = JSON.parse(execFileSync("cargo", [
    "metadata", "--locked", "--offline", "--format-version", "1",
    "--filter-platform", "aarch64-apple-darwin",
  ], {
    cwd: projectRoot,
    encoding: "utf8",
    maxBuffer: 16 * 1024 * 1024,
    stdio: ["ignore", "pipe", "inherit"],
  }));
  const packages = new Map(metadata.packages.map((pkg) => [pkg.id, pkg]));
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const members = new Set(metadata.workspace_members);
  const pending = [...members];
  const visited = new Set();
  const crates = [];

  while (pending.length > 0) {
    const id = pending.pop();
    if (visited.has(id)) continue;
    visited.add(id);

    const pkg = packages.get(id);
    if (pkg.targets.some((target) => target.kind.includes("proc-macro"))) continue;
    if (!members.has(id)) crates.push(pkg);

    for (const dependency of nodes.get(id).deps) {
      if (dependency.dep_kinds.some((kind) => kind.kind === null)) {
        pending.push(dependency.pkg);
      }
    }
  }

  return crates.sort((a, b) => a.name.localeCompare(b.name, "en") || a.version.localeCompare(b.version, "en"));
}

function licenseFiles(crate, crateDirectory, licenseDirectory, overrides) {
  const files = new Map();
  if (crate.license_file) {
    const path = resolve(crateDirectory, crate.license_file);
    if (existsSync(path)) files.set(path, relative(crateDirectory, path));
  }

  const entries = readdirSync(crateDirectory, { withFileTypes: true });
  entries.sort((a, b) => a.name.localeCompare(b.name, "en"));
  for (const entry of entries) {
    if (entry.isFile() && rootLicenseName.test(entry.name)) {
      files.set(join(crateDirectory, entry.name), entry.name);
    }
  }

  for (const name of overrides[crate.name + "@" + crate.version] ?? []) {
    files.set(join(licenseDirectory, name), name);
  }
  return files;
}

function crateKey({ name, version, source }) {
  return JSON.stringify([name, version, source]);
}

function lockedChecksums(projectRoot) {
  const lockfile = readFileSync(join(projectRoot, "Cargo.lock"), "utf8");
  const entries = new Map();
  for (const section of lockfile.split(/^\[\[package\]\]\s*$/m).slice(1)) {
    const fields = Object.fromEntries(Array.from(
      section.matchAll(/^(name|version|source|checksum) = "([^"\r\n]+)"$/gm),
      ([, key, value]) => [key, value],
    ));
    if (fields.checksum) entries.set(crateKey(fields), fields.checksum);
  }
  return entries;
}

function writeMplArchive(crate, crateDirectory, name, checksums, download, destination) {
  const isRegistry = /^(registry|sparse)\+/.test(crate.source ?? "");
  if (!isRegistry) {
    execFileSync("/usr/bin/tar", [
      "--disable-copyfile", "--no-acls", "--no-xattrs", "--no-fflags",
      "--uid", "0", "--gid", "0", "--uname", "root", "--gname", "wheel",
      "--exclude", ".cargo-ok", "-czf", destination,
      "-C", dirname(crateDirectory), basename(crateDirectory),
    ], { stdio: "inherit" });
    return;
  }

  const checksum = checksums.get(crateKey(crate));
  if (!checksum) throw new Error("MPL source has no locked checksum: " + name);
  const registry = dirname(crateDirectory);
  const cache = resolve(registry, "../../cache", basename(registry), name + ".crate");
  if (existsSync(cache)) {
    copyFileSync(cache, destination);
  } else if (download) {
    execFileSync("/usr/bin/curl", [
      "--disable", "--fail", "--silent", "--show-error", "--location", "--proto", "=https",
      "--connect-timeout", "10", "--max-time", "60", "--output", destination, download,
    ], { stdio: "inherit" });
  } else {
    throw new Error("Missing registry source archive: " + cache);
  }

  const actual = createHash("sha256").update(readFileSync(destination)).digest("hex");
  if (actual !== checksum) throw new Error("MPL source checksum differs from Cargo.lock: " + name);
}

export function writeRustDistributionNotices(projectRoot, licenseDirectory, stagingPath) {
  const overrides = JSON.parse(readFileSync(join(licenseDirectory, "rust-license-overrides.json"), "utf8"));
  const crates = runtimeCrates(projectRoot);
  const checksums = lockedChecksums(projectRoot);
  const noticesName = "rust-notices.md";
  const archiveDirectory = "mpl-source";
  const notice = [
    "# Rust dependency notices",
    "",
    "These notices cover normal dependencies in Bushlark's locked Cargo graph for Apple Silicon macOS.",
    "Each MPL-2.0 dependency links to the corresponding source archive in this bundle.",
    "Registry archives are distributed in their original form and verified against Cargo.lock.",
    "See the [Mozilla Public License 2.0](mpl-2.0.txt).",
    "",
  ];

  mkdirSync(join(stagingPath, archiveDirectory));
  for (const crate of crates) {
    const name = crate.name + "-" + crate.version;
    const crateDirectory = dirname(crate.manifest_path);
    const download = cratesIoSources.has(crate.source)
      ? "https://static.crates.io/crates/" + crate.name + "/" + name + ".crate"
      : null;
    const source = download ?? crate.source ?? "local path";

    notice.push(
      "## " + crate.name + " " + crate.version,
      "",
      "SPDX: `" + (crate.license ?? "Unspecified") + "`",
      "",
      "Source: " + (download ? "<" + download + ">" : "`" + source + "`"),
      "",
    );

    if (crate.license?.includes("MPL-2.0")) {
      const archive = archiveDirectory + "/" + name + ".tar.gz";
      writeMplArchive(crate, crateDirectory, name, checksums, download, join(stagingPath, archive));
      notice.push("Corresponding source: [`" + archive + "`](" + archive + ")", "");
    }

    const files = licenseFiles(crate, crateDirectory, licenseDirectory, overrides);
    if (overrides[crate.name + "@" + crate.version] || files.size === 0) {
      const authors = crate.authors.map((author) => author.replace(/ <[^<>]*>$/, ""));
      if (authors.length) notice.push("Authors in Cargo.toml: " + authors.join(", "), "");
      const vcs = join(crateDirectory, ".cargo_vcs_info.json");
      if (existsSync(vcs)) {
        const revision = JSON.parse(readFileSync(vcs, "utf8")).git?.sha1;
        if (revision) notice.push("Upstream revision: `" + revision + "`", "");
      }
    }
    if (files.size === 0) {
      if (!["MIT/Apache-2.0", "MIT OR Apache-2.0"].includes(crate.license)) {
        throw new Error("Missing license text for " + name + ". Source: " + source);
      }
      notice.push("Distributed under the [Apache License 2.0](bushlark.txt).", "");
    }

    for (const [path, filename] of files) {
      const licenseText = readFileSync(path, "utf8");
      let fence = "```";
      while (licenseText.includes(fence)) fence += "`";
      const lineEnd = licenseText.endsWith("\n") ? "" : "\n";
      notice.push("### `" + filename + "`", "", fence + "\n" + licenseText + lineEnd + fence, "");
    }
  }

  writeFileSync(join(stagingPath, noticesName), notice.join("\n"));
}
