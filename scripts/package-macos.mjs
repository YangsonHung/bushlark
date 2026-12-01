import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  renameSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { writeRustDistributionNotices } from "./rust-distribution-notices.mjs";

function run(command, args) {
  return execFileSync(command, args, {
    encoding: "utf8",
    stdio: ["ignore", "pipe", "inherit"],
  }).trim();
}

if (process.platform !== "darwin") {
  throw new Error("The macOS package must be built on macOS.");
}

const projectRoot = fileURLToPath(new URL("../", import.meta.url));
const { productName, version, identifier, bundle } = JSON.parse(
  readFileSync(join(projectRoot, "src-tauri", "tauri.conf.json"), "utf8"),
);
if (productName !== "Bushlark" || typeof version !== "string" || !/^\d[0-9a-zA-Z.+-]*$/.test(version)) {
  throw new Error("Expected the Bushlark product name and a version suitable for an output path.");
}

const targetRoot = join(projectRoot, "target");

function runTauri(...args) {
  execFileSync("pnpm", ["exec", "tauri", ...args], {
    cwd: projectRoot,
    env: { ...process.env, CARGO_TARGET_DIR: targetRoot },
    stdio: "inherit",
  });
}

let trashFailed = false;

function trash(path) {
  try {
    run("/usr/bin/trash", [path]);
  } catch (error) {
    trashFailed = true;
    throw error;
  }
}

const appName = productName + ".app";
const appPath = join(targetRoot, "release", "bundle", "macos", appName);

runTauri("build", "--no-bundle");
const releaseRoot = join(targetRoot, "macos-release");
const releasePath = join(releaseRoot, version);
const dmgName = productName + "_" + version + "_aarch64.dmg";
const outputNames = [dmgName, "SHA256SUMS", "bushlark.rb"];

mkdirSync(releaseRoot, { recursive: true });
const stagingPath = mkdtempSync(join(releaseRoot, ".package-"));

try {
  const resources = Object.fromEntries(bundle.resources.map((path) => [path, path]));
  resources["../dist/frontend-notices.md"] = "licenses/frontend-notices.md";
  resources["../node_modules/tailwindcss/LICENSE"] = "licenses/tailwindcss.txt";
  resources["../LICENSE"] = "licenses/bushlark.txt";
  resources["licenses/mpl-2.0.txt"] = "licenses/mpl-2.0.txt";
  for (const file of writeRustDistributionNotices(projectRoot, stagingPath)) {
    const source = relative(join(projectRoot, "src-tauri"), join(stagingPath, file));
    resources[source] = "licenses/" + file;
  }

  run("/usr/bin/osascript", ["-l", "JavaScript", "-e", `
    ObjC.import("AppKit");
    function run([identifier]) {
      const runningApplications = () =>
        $.NSRunningApplication.runningApplicationsWithBundleIdentifier(identifier);
      const applications = runningApplications();
      for (let index = 0; index < applications.count; index++) {
        // JXA invokes Objective-C methods without arguments through property access.
        void applications.objectAtIndex(index).terminate;
      }

      const deadline = Date.now() + 10000;
      while (runningApplications().count > 0) {
        if (Date.now() >= deadline) {
          throw new Error("Bushlark is still running. Quit it and run packaging again.");
        }
        $.NSThread.sleepForTimeInterval(0.1);
      }
    }
  `, identifier]);
  if (lstatSync(appPath, { throwIfNoEntry: false })) {
    trash(appPath);
  }
  runTauri("bundle", "--bundles", "app", "--config", JSON.stringify({ bundle: { resources } }));

  const imageRoot = join(stagingPath, "image");
  const stagedApp = join(imageRoot, appName);
  const stagedRelease = join(stagingPath, "release");
  mkdirSync(imageRoot);
  mkdirSync(stagedRelease);

  const infoPath = join(appPath, "Contents", "Info.plist");
  const info = JSON.parse(run("/usr/bin/plutil", ["-convert", "json", "-o", "-", infoPath]));
  const minimumMacOS = bundle.macOS.minimumSystemVersion;
  if (
    info.CFBundleIdentifier !== identifier ||
    info.CFBundleShortVersionString !== version ||
    info.CFBundleExecutable !== "bushlark" ||
    info.LSMinimumSystemVersion !== minimumMacOS
  ) {
    throw new Error("The app bundle does not match the current config. Build " + appName + " again.");
  }

  const executable = join(appPath, "Contents", "MacOS", info.CFBundleExecutable);
  if (run("/usr/bin/lipo", ["-archs", executable]) !== "arm64") {
    throw new Error("The release requires an arm64 application bundle.");
  }

  const verifySignature = ["--verify", "--deep", "--strict", appPath];
  const signature = spawnSync("/usr/bin/codesign", verifySignature, { stdio: "ignore" });
  if (signature.error) throw signature.error;
  if (signature.status !== 0) {
    run("/usr/bin/codesign", ["--force", "--sign", "-", appPath]);
    run("/usr/bin/codesign", verifySignature);
  }

  run("/usr/bin/ditto", [appPath, stagedApp]);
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

  const existing = lstatSync(releasePath, { throwIfNoEntry: false });
  if (existing) {
    if (
      !existing.isDirectory() ||
      readdirSync(releasePath, { withFileTypes: true })
        .some((entry) => !entry.isFile() || !outputNames.includes(entry.name))
    ) {
      throw new Error("The release path contains entries other than the generated package: " + releasePath);
    }
    trash(releasePath);
  }

  renameSync(stagedRelease, releasePath);
  console.log("macOS package ready in " + releasePath);
} finally {
  if (!trashFailed) trash(stagingPath);
}
