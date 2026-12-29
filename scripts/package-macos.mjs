import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  renameSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { writeRustDistributionNotices } from "./rust-distribution-notices.mjs";

const projectRoot = fileURLToPath(new URL("../", import.meta.url));
const targetRoot = join(projectRoot, "target");
const productName = "Bushlark";
const executableName = "bushlark";
const identifier = "com.yangsonhung.bushlark";
const minimumMacOS = "13.3";
const appName = productName + ".app";
const appPath = join(targetRoot, "macos", appName);
const releaseRoot = join(targetRoot, "macos");

function run(command, args, input) {
  return execFileSync(command, args, {
    cwd: projectRoot,
    input,
    encoding: "utf8",
    stdio: [input ? "pipe" : "ignore", "pipe", "inherit"],
  }).trim();
}

function assembleApp(path, version) {
  const contents = join(path, "Contents");
  const resources = join(contents, "Resources");
  const licenses = join(resources, "licenses");
  const executable = join(contents, "MacOS", executableName);
  mkdirSync(dirname(executable), { recursive: true });
  mkdirSync(licenses, { recursive: true });

  copyFileSync(join(targetRoot, "release", executableName), executable);
  if (run("/usr/bin/lipo", ["-archs", executable]) !== "arm64") {
    throw new Error("The release requires an arm64 executable.");
  }
  copyFileSync(join(projectRoot, "resources", "icons", "icon.icns"), join(resources, "icon.icns"));
  const licenseDirectory = join(projectRoot, "resources", "licenses");
  copyFileSync(join(projectRoot, "LICENSE"), join(licenses, "bushlark.txt"));
  for (const name of [
    "interface-themes.txt", "vscode-icons.txt", "uiw-codemirror-themes.txt",
    "inter.txt", "jetbrains-mono.txt", "mpl-2.0.txt",
  ]) {
    copyFileSync(join(licenseDirectory, name), join(licenses, name));
  }
  writeRustDistributionNotices(projectRoot, licenseDirectory, licenses);

  const info = {
    CFBundleName: productName,
    CFBundleDisplayName: productName,
    CFBundleExecutable: executableName,
    CFBundleIdentifier: identifier,
    CFBundleIconFile: "icon.icns",
    CFBundlePackageType: "APPL",
    CFBundleShortVersionString: version,
    CFBundleVersion: version,
    CFBundleInfoDictionaryVersion: "6.0",
    LSMinimumSystemVersion: minimumMacOS,
    NSHighResolutionCapable: true,
    NSPrincipalClass: "NSApplication",
  };
  const plist = join(contents, "Info.plist");
  run("/usr/bin/plutil", ["-convert", "xml1", "-o", plist, "--", "-"], JSON.stringify(info));
  run("/usr/bin/plutil", ["-lint", plist]);
  run("/usr/bin/codesign", ["--force", "--sign", "-", path]);
  run("/usr/bin/codesign", ["--verify", "--deep", "--strict", path]);
  const startup = execFileSync(executable, ["--check-startup"], {
    encoding: "utf8", timeout: 30000, stdio: ["ignore", "pipe", "inherit"],
  }).trim();
  if (startup !== "Bushlark " + version + " ready") {
    throw new Error("The signed application failed to open its native window.");
  }
}

if (process.platform !== "darwin") {
  throw new Error("The macOS package must be built on macOS.");
}

const metadata = JSON.parse(run("cargo", [
  "metadata", "--locked", "--offline", "--format-version", "1", "--no-deps",
]));
const version = metadata.packages.find((pkg) => pkg.name === executableName)?.version;
if (!version || !/^\d+\.\d+\.\d+$/.test(version)) {
  throw new Error("Expected a numeric Bushlark release version in Cargo.toml.");
}

const releasePath = join(releaseRoot, version);
const dmgName = productName + "_" + version + "_aarch64.dmg";
const outputNames = [dmgName, "SHA256SUMS", "bushlark.rb"];
const existing = lstatSync(releasePath, { throwIfNoEntry: false });
if (existing && (!existing.isDirectory() ||
    readdirSync(releasePath, { withFileTypes: true })
      .some((entry) => !entry.isFile() || !outputNames.includes(entry.name)))) {
  throw new Error("Unexpected files at the release path: " + releasePath);
}

const existingApp = lstatSync(appPath, { throwIfNoEntry: false });
if (existingApp && (!existingApp.isDirectory() ||
    run("/usr/bin/plutil", ["-extract", "CFBundleIdentifier", "raw", "-o", "-",
      join(appPath, "Contents", "Info.plist")]) !== identifier)) {
  throw new Error("Unexpected application at the bundle path: " + appPath);
}

execFileSync("cargo", ["build", "--locked", "--release", "-p", executableName, "-j", "4"], {
  cwd: projectRoot,
  env: { ...process.env, CARGO_TARGET_DIR: targetRoot },
  stdio: "inherit",
});

mkdirSync(releaseRoot, { recursive: true });
mkdirSync(dirname(appPath), { recursive: true });
const stagingPath = mkdtempSync(join(releaseRoot, ".package-"));
try {
  const imageRoot = join(stagingPath, "image");
  const stagedApp = join(imageRoot, appName);
  const stagedRelease = join(stagingPath, "release");
  mkdirSync(stagedRelease);
  assembleApp(stagedApp, version);
  symlinkSync("/Applications", join(imageRoot, "Applications"));

  const dmgPath = join(stagedRelease, dmgName);
  run("/usr/bin/hdiutil", [
    "create", "-format", "UDZO", "-fs", "HFS+", "-volname", productName,
    "-srcfolder", imageRoot, dmgPath,
  ]);
  run("/usr/bin/hdiutil", ["verify", dmgPath]);

  const sha256 = createHash("sha256").update(readFileSync(dmgPath)).digest("hex");
  writeFileSync(join(stagedRelease, "SHA256SUMS"), sha256 + "  " + dmgName + "\n");
  const dmgURL = pathToFileURL(join(releasePath, dmgName)).href;
  writeFileSync(join(stagedRelease, "bushlark.rb"), [
    'cask "bushlark" do',
    '  version "' + version + '"',
    '  sha256 "' + sha256 + '"',
    "",
    "  url " + JSON.stringify(dmgURL),
    '  name "Bushlark"',
    '  desc "Desktop Git client"',
    '  homepage "https://github.com/YangsonHung/bushlark"',
    "",
    "  depends_on arch: :arm64",
    "  depends_on macos: :ventura",
    "",
    '  app "Bushlark.app"',
    "end",
    "",
  ].join("\n"));

  if (existingApp) rmSync(appPath, { recursive: true });
  renameSync(stagedApp, appPath);
  if (existing) rmSync(releasePath, { recursive: true });
  renameSync(stagedRelease, releasePath);
  console.log("macOS application ready at " + appPath);
  console.log("macOS package ready in " + releasePath);
} finally {
  rmSync(stagingPath, { recursive: true, force: true });
}
