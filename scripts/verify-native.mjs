import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const project = fileURLToPath(new URL("../", import.meta.url));
const binary = join(project, "target/debug/bushlark");
execFileSync("cargo", ["build", "--locked", "--features", "driver", "-p", "bushlark", "-j", "4"], {
  cwd: project,
  env: { ...process.env, CARGO_TARGET_DIR: join(project, "target"), CARGO_PROFILE_DEV_DEBUG: "0", CARGO_INCREMENTAL: "0" },
  stdio: "inherit",
});

const root = realpathSync(mkdtempSync(join(tmpdir(), "bushlark-ui-")));
const env = {
  ...process.env,
  GIT_CONFIG_GLOBAL: "/dev/null",
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_SEQUENCE_EDITOR: "/usr/bin/true",
  GIT_EDITOR: "/usr/bin/true",
  BUSHLARK_TEST_HOME: join(root, "settings"),
  GPUI_KIT_DRIVER: "stdin",
  GPUI_KIT_DRIVER_SIZE: "1220x740",
};
for (const key of ["GIT_DIR", "GIT_COMMON_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY"]) {
  delete env[key];
}

function git(repo, ...args) {
  return execFileSync("/usr/bin/git", ["-C", repo, ...args], {
    env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"],
  });
}

function init(name) {
  const path = join(root, name);
  mkdirSync(path);
  git(path, "init", "--quiet", "--template=", "--initial-branch=main");
  git(path, "config", "user.name", "Bushlark Fixture");
  git(path, "config", "user.email", "fixture@example.invalid");
  git(path, "config", "core.hooksPath", "/dev/null");
  git(path, "config", "commit.gpgSign", "false");
  return path;
}

async function withWindow(repo, check, settings = env.BUSHLARK_TEST_HOME) {
  const app = spawn(binary, [repo].flat(), {
    cwd: root, env: { ...env, BUSHLARK_TEST_HOME: settings }, stdio: ["pipe", "pipe", "inherit"],
  });
  const exit = once(app, "exit");
  const replies = createInterface({ input: app.stdout })[Symbol.asyncIterator]();
  const timer = setTimeout(() => app.kill(), 60000);
  async function command(step) {
    app.stdin.write(step + "\n");
    const { value, done } = await replies.next();
    assert(!done, "Bushlark stopped during " + step);
    const reply = JSON.parse(value);
    assert(reply.ok, step + " failed. " + reply.error);
    return reply;
  }
  async function until(step, matches) {
    for (let i = 0; i < 75; i++) {
      const state = await command(step);
      if (matches(state)) return state;
      await command("wait 100");
    }
    assert.fail("Timed out on " + step);
  }
  const ready = (id, label) => until("find id:" + id, ({ elements }) =>
    elements.some(item => item.visible && !item.disabled && (!label || item.label === label)));
  const click = async (id, options = "") => {
    await ready(id);
    await command("click id:" + id + " " + options);
  };
  async function switchProject(path) {
    const title = basename(path) + " — Bushlark";
    const { windows } = await until("windows", state => state.windows.some(win => win.title === title));
    const project = windows.find(win => win.title === title);
    await click("project-switcher");
    await ready("project-window-" + project.id, basename(path));
    await click("project-window-" + project.id);
    await until("find id:projects-menu", state => state.count === 0);
    await command("target " + project.id);
    return project.id;
  }
  try {
    const count = Array.isArray(repo) ? Math.max(1, repo.length) : 1;
    const { windows } = await until("windows", state => state.windows.length === count);
    assert(windows.every(win => !win.visible));
    await check({ command, click, ready, until, switchProject, main: windows[0].id });
  } finally {
    app.stdin.end();
    const [code] = await exit;
    clearTimeout(timer);
    assert.equal(code, 0, "Native window exited with an error");
  }
}

async function launcherRoundTrip() {
  const settings = join(root, "launcher-settings");
  mkdirSync(settings);
  const last = init("keyboard-repository");
  const exact = init("keyboard");
  const recent = Array.from({ length: 15 }, (_, i) => ({ path: join(root, "previous-" + i), branch: "main" }));
  recent[0] = { path: exact, branch: "main" };
  recent.push({ path: last, branch: "main" });
  writeFileSync(join(settings, "settings.json"), JSON.stringify({ recent }));
  await withWindow([], async ({ command, until, ready }) => {
    const size = (width, height) => until("windows", ({ windows: [win] }) => win.width === width && win.height === height);
    await command("resize 880 580");
    await size(880, 580);
    await command("key end");
    await ready("recent-15");
    await command("key enter");
    await until("windows", ({ windows: [win] }) => win.title.startsWith(basename(last)));
    await command("resize 1280 730");
    await size(1280, 730);
    for (let i = 0; i < 2; i++) {
      await command("key cmd-shift-w");
      await size(880, 580);
      await ready("recent-0");
      await command("key enter");
      await size(1280, 730);
    }
    await command("key cmd-shift-w");
    await ready("recent-0");
    await command('click label:"Search or paste a path"');
    await command("type " + exact);
    await command("key enter");
    const opened = await until("windows", ({ windows: [win] }) => win.title !== "Bushlark");
    assert.equal(opened.windows[0].title, basename(exact) + " — Bushlark");
  }, settings);
  console.log("PASS  keyboard navigation restores each window size and opens an exact path over prefix matches");
}

async function projectWindows() {
  const first = init("workbench-one");
  const recent = init("workbench-two");
  const settings = join(root, "window-settings");
  mkdirSync(settings);
  const nested = join(first, "nested");
  mkdirSync(nested);
  writeFileSync(join(settings, "settings.json"), JSON.stringify({
    recent: [{ path: recent, branch: "main" }],
  }));
  await withWindow(first, async ({ command, click, ready, until, switchProject, main }) => {
    await until("windows", state => state.windows[0].title.startsWith(basename(first)));
    await click("project-switcher");
    await command("key enter");
    await ready("submit", "Choose Destination…");
    await command("key escape");
    await until("find id:submit", state => state.count === 0);
    await command("key cmd-shift-w");
    await ready("recent-0");
    await command("key enter");
    await ready("branch");
    await click("project-switcher");
    await command("key t");
    await command("key w");
    await ready("project-recent-0", basename(recent));
    await command("key enter");
    const { windows } = await until("windows", state => state.windows.length === 2);
    assert(windows.every(win => !win.visible));
    const second = await switchProject(recent);
    assert.notEqual(second, main);
    await command("key cmd-k");
    await command("type keep this draft");
    assert.equal(await switchProject(first), main);
    await click("project-switcher");
    await click("project-command-3");
    const launcher = await until("windows", state => state.windows.some(win => win.title === "Bushlark"));
    await command("target " + launcher.windows.find(win => win.title === "Bushlark").id);
    await command('click label:"Search or paste a path"');
    await command("type " + nested);
    await command("key enter");
    await until("find id:opening-project", state => state.count === 0);
    assert.equal((await command("windows")).windows.length, 3);
    await command("key cmd-w");
    await until("windows", state => state.windows.length === 2);
    await command("target " + main);
    assert.equal(await switchProject(recent), second);
    await click("project-switcher");
    await command("move id:project-window-" + second);
    await click("close-project-" + second);
    await ready("submit", "Close Repository");
    await command("key escape");
    await until("find id:submit", state => state.count === 0);
    await command("key cmd-shift-w");
    await ready("submit", "Close Repository");
    await click("submit");
    const remaining = await until("windows", state => state.windows.length === 1);
    assert.equal(remaining.windows[0].id, main);
    assert.equal(remaining.windows[0].title, basename(first) + " — Bushlark");
    await command("target " + main);
    await click("project-switcher");
    await command("move id:project-window-" + main);
    await click("close-project-" + main);
    await ready("recent-0");
  }, settings);
  console.log("PASS  project menu opens, filters, reuses and closes independent windows without losing drafts");
}

async function appearancePreview() {
  const repo = init("appearance");
  const settings = join(root, "appearance-settings");
  mkdirSync(settings);
  const file = join(settings, "settings.json");
  writeFileSync(file, JSON.stringify({
    preferences: { theme: "github-light", editor_theme: "legacy", wrap: true },
  }));
  const saved = () => JSON.parse(readFileSync(file, "utf8")).preferences;
  await withWindow(repo, async ({ command, click, ready, until }) => {
    await ready("branch");
    assert.equal(saved().theme, "light");
    assert.equal(saved().editor_theme, undefined);
    await click("settings");
    await click("dark-theme");
    await click("cancel-settings");
    await until("find id:save-settings", state => !state.count);
    await click("settings");
    await click("save-settings");
    await until("find id:save-settings", state => !state.count);
    assert.equal(saved().theme, "light");
    await click("settings");
    await click("dark-theme");
    await click("save-settings");
    await until("find id:save-settings", state => !state.count);
    assert.equal(saved().theme, "dark");
    assert.equal(saved().wrap, true);
  }, settings);
  console.log("PASS  legacy light preference migrates and cancelling a theme preview keeps the saved appearance");
}

async function stagedCommitDuringPreview() {
  const settings = join(root, "staging-settings");
  mkdirSync(settings);
  writeFileSync(join(settings, "settings.json"), JSON.stringify({ preferences: { staging: true } }));
  const other = init("settings-owner");
  const repo = init("staged-work");
  for (const name of ["included", "private"]) writeFileSync(join(repo, name), "base\n");
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "base");
  writeFileSync(join(repo, "included"), "next\n");
  git(repo, "add", "included");
  writeFileSync(join(repo, "private"), "keep local\n");
  await withWindow([repo, other], async ({ command, click, ready, until, switchProject }) => {
    const source = await switchProject(repo);
    await ready("staged-name-0");
    const owner = await switchProject(other);
    await click("settings");
    await click("settings-page-3");
    await click("staging");
    await command("target " + source);
    await switchProject(repo);
    await command("key cmd-k");
    await command("type staged only");
    await click("commit");
    await until("windows", () => git(repo, "log", "-1", "--format=%s").trim() === "staged only");
    assert.equal(git(repo, "show", "HEAD:included"), "next\n");
    assert.equal(git(repo, "show", "HEAD:private"), "base\n");
    assert.equal(readFileSync(join(repo, "private"), "utf8"), "keep local\n");
    await command("target " + owner);
    await click("cancel-settings");
  }, settings);
  console.log("PASS  a pending preference in another window cannot change the source of a staged commit");
}

async function treeIndexSelection() {
  const repo = init("tree-index");
  const settings = join(root, "tree-index-settings");
  mkdirSync(settings);
  writeFileSync(join(settings, "settings.json"), JSON.stringify({ preferences: { staging: true } }));
  for (const name of ["a", "b", "c"]) writeFileSync(join(repo, name), "base\n");
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "base");
  writeFileSync(join(repo, "a"), "index\n");
  git(repo, "add", "a");
  writeFileSync(join(repo, "a"), "private\n");
  writeFileSync(join(repo, "b"), "next\n");
  writeFileSync(join(repo, "c"), "skip\n");
  await withWindow(repo, async ({ command, click, ready, until }) => {
    await click("staged-name-0");
    await click("work-name-1", "mods=cmd");
    await command("key space");
    await ready("staged-name-1");
    assert.equal(git(repo, "show", ":a"), "index\n");
    assert.equal(git(repo, "show", ":b"), "next\n");
    await command("key space");
    await command("wait 400");
    assert.equal(git(repo, "diff", "--cached", "--name-only"), "a\nb\n");
    await click("work-name-2");
    await click("work-name-2", "mods=cmd");
    await command("key cmd-alt-a");
    await command("wait 400");
    assert.equal(git(repo, "show", ":c"), "base\n");
    await click("view-options");
    await command('click label:"Use the staging area"');
    await ready("include-0");
    await click("view-options");
    await command('click label:"Staging State"');
    await until("find id:work-name-0", reply => !reply.count);
    assert.equal((await command("find id:include-0")).count, 1);
    await ready("staged-name-0");
    assert.equal(readFileSync(join(repo, "a"), "utf8"), "private\n");
  }, settings);
  console.log("PASS  mixed layers, a vanished row and a cancelled selection never stage or unstage other edits");
}

async function treeFolderActions() {
  const repo = init("tree-folders");
  for (const dir of ["a", "b"]) mkdirSync(join(repo, dir));
  const files = ["a/first", "b/one", "b/two"];
  for (const path of files) writeFileSync(join(repo, path), "base\n");
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "base");
  for (const path of files) writeFileSync(join(repo, path), "changed\n");
  writeFileSync(join(repo, "b/new"), "new\n");
  await withWindow(repo, async ({ command, click, ready, until }) => {
    await click("work-name-0");
    await click("work-name-1", "mods=shift");
    await command("key cmd-alt-a");
    await ready("staged-name-1");
    assert.equal(git(repo, "diff", "--cached", "--name-only"), "a/first\nb/one\n");
    await click("change-node-3", "right");
    await command('click label:"Unstage"');
    await ready("work-name-1");
    assert.equal(git(repo, "diff", "--cached", "--name-only"), "a/first\n");
    await click("all-Changes");
    await click("include-folder-3");
    await click("collapse-changes");
    await until("find id:work-name-1", r => r.count === 0);
    await click("expand-changes");
    await ready("work-name-1");
    await click("preview-diff");
    await click("work-name-1");
    await ready("move-diff");
    await click("work-name-2");
    await ready("close-tab-0");
    assert.equal((await command("find id:close-tab-1")).count, 0);
    await click("collapse-changes");
    await click("locate-change");
    await ready("work-name-2");
    await click("preview-diff");
    await command("key cmd-k");
    await command("type selected folder");
    await click("commit");
    await until("windows", () => git(repo, "log", "-1", "--format=%s").trim() === "selected folder");
    assert.equal(git(repo, "diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"), "b/one\nb/two\n");
    assert.equal(git(repo, "show", ":a/first"), "changed\n");
    assert.equal(readFileSync(join(repo, "b/new"), "utf8"), "new\n");
  }, join(root, "tree-folder-settings"));
  console.log("PASS  shift ranges stop at the file, directory checks survive preview and preserve unrelated staged files");
}

async function replacementAfterRemoval() {
  const repo = init("replacement");
  const settings = join(root, "replacement-settings");
  mkdirSync(settings);
  writeFileSync(join(repo, "old.txt"), "original\n");
  git(repo, "add", "old.txt");
  git(repo, "commit", "-qm", "base");
  git(repo, "rm", "--cached", "old.txt");
  writeFileSync(join(repo, "old.txt"), "replacement\n");
  writeFileSync(join(settings, "settings.json"), JSON.stringify({
    preferences: { mix_untracked: true },
    repositories: { [repo]: { lists: { Cleanup: ["old.txt"] } } },
  }));
  await withWindow(repo, async ({ until }) => {
    await until("find role:checkbox", state => state.elements.some(el => el.label === "Cleanup") &&
      state.elements.filter(el => el.label === "old.txt").length === 2);
  }, settings);
  console.log("PASS  a staged deletion in a changelist does not hide an untracked file with the same path");
}

async function settingsErrors() {
  const first = init("settings-first");
  const second = init("settings-second");
  const settings = join(root, "damaged-settings");
  mkdirSync(settings);
  const file = join(settings, "settings.json");
  writeFileSync(file, "{");
  await withWindow([first, second], async ({ ready, switchProject }) => {
    await switchProject(first);
    await ready("branch");
    await switchProject(second);
    await ready("branch");
  }, settings);
  assert.equal(readFileSync(file, "utf8"), "{");
  console.log("PASS  invalid settings leave both project windows usable and preserve the original file");
}

async function filteredRollback() {
  const repo = init("filtered-rollback");
  mkdirSync(join(repo, "src"));
  const first = join(repo, "src/one.txt");
  const second = join(repo, "src/two.txt");
  writeFileSync(first, "base\n");
  writeFileSync(second, "base\n");
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "base");
  writeFileSync(first, "stashed\n");
  git(repo, "stash", "push", "-m", "review");
  const stash = git(repo, "rev-parse", "refs/stash");
  writeFileSync(first, "staged\n");
  git(repo, "add", "src/one.txt");
  const staged = git(repo, "write-tree");
  writeFileSync(first, "working\n");
  writeFileSync(second, "private\n");
  const untracked = join(repo, "src/new.txt");
  writeFileSync(untracked, "local\n");
  await withWindow(repo, async ({ command, click, ready, until }) => {
    await click("stash-page");
    await ready("stash-menu-0");
    await click("commit-page");
    await click("collapse-changes");
    await click("find-file");
    await command("type one.txt");
    await ready("include-0", "src/one.txt");
    await click("change-node-1");
    await click("rollback-changes");
    await ready("submit", "Discard");
    await click("submit");
    await until("windows", () => readFileSync(first, "utf8") === "staged\n");
    assert.equal(git(repo, "write-tree"), staged);
    assert.equal(readFileSync(second, "utf8"), "private\n");
    assert.equal(readFileSync(untracked, "utf8"), "local\n");
    assert.equal(git(repo, "stash", "list", "--format=%H"), stash);
    await click("find-file");
    await until("find id:include-1", state => state.count === 0);
    await click("expand-changes");
    await ready("include-1", "src/two.txt");
  }, join(root, "filtered-settings"));
  console.log("PASS  a filtered folder restores only matching unstaged changes and leaves the stash and index intact");
}

async function customAppearance() {
  const repo = init("custom-colors");
  const settings = join(root, "custom-settings");
  const saved = () => JSON.parse(readFileSync(join(settings, "settings.json"), "utf8")).preferences;
  await withWindow(repo, async ({ command, click, ready, until }) => {
    await ready("branch");
    await click("settings");
    async function edit(id, value) {
      await click(id);
      await command('click label:"Hex color"');
      await command("key cmd-a");
      await command("type " + value);
    }
    await edit("color-accent", "#BADHEX");
    await until("find id:save-settings", state => state.elements.some(el => el.disabled));
    await edit("color-accent", "#BC83ED");
    await edit("color-added", "#65DCB2");
    await click("light-theme");
    await edit("color-accent", "#236C57");
    await click("save-settings");
    await until("find id:save-settings", state => !state.count);
    assert.equal(saved().dark_colors.accent, 0xbc83ed);
    assert.equal(saved().dark_colors.added, 0x65dcb2);
    assert.equal(saved().light_colors.accent, 0x236c57);
    await click("settings");
    await click("reset-theme");
    await click("cancel-settings");
    await until("find id:save-settings", state => !state.count);
    assert.equal(saved().light_colors.accent, 0x236c57);
  }, settings);
  await withWindow(repo, async ({ command, click, ready, until }) => {
    await ready("branch");
    await click("settings");
    const hex = () => command('find label:"Hex color"');
    await ready("light-theme");
    assert.equal((await hex()).elements[0].value, "#236C57");
    await click("dark-theme");
    assert.equal((await hex()).elements[0].value, "#BC83ED");
    await click("reset-color");
    await click("save-settings");
    await until("find id:save-settings", state => !state.count);
    assert.equal(saved().dark_colors.accent, null);
    assert.equal(saved().dark_colors.added, 0x65dcb2);
    assert.equal(saved().light_colors.accent, 0x236c57);
  }, settings);
  console.log("PASS  light and dark color overrides survive restart, validation, cancellation and single-color reset");
}

async function partialCommit() {
  const repo = init("changes");
  const file = join(repo, "main.rs");
  const original = Array.from({ length: 30 }, (_, i) => "fn line_" + i + "() {}\n").join("");
  const selected = original.replace("line_26", "last");
  const working = selected.replace("line_2()", "first()");
  writeFileSync(file, original);
  writeFileSync(join(repo, "keep"), "base\n");
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "base");
  writeFileSync(join(repo, "keep"), "already staged\n");
  git(repo, "add", "keep");
  writeFileSync(file, working);
  await withWindow(repo, async ({ command, click, ready, until, main }) => {
    await ready("copy-oid");
    await click("include-0");
    await click("work-name-1", "count=2");
    await ready("hunk-action", "Stage Hunk 1/2");
    await click("next-change");
    await ready("hunk-action", "Stage Hunk 2/2");
    await click("include-part");
    await ready("include-part", "Exclude from commit");
    assert.equal(git(repo, "show", ":main.rs"), original);
    await click("move-diff");
    const { windows } = await until("windows", state => state.windows.length === 2);
    const child = windows.find(window => window.title === "main.rs — " + repo);
    assert(child && !child.visible);
    await command("target " + child.id);
    await click("switch-diff");
    await click("move-diff");
    await until("windows", state => state.windows.length === 1);
    await command("target " + main);
    await ready("include-part", "Exclude from commit");
    await command("key cmd-k");
    await command("type native selection");
    await command("key cmd-enter");
    await ready("hunk-action", "Stage Hunk 1/1");
    assert.equal(git(repo, "log", "-1", "--format=%s").trim(), "native selection");
    assert.equal(git(repo, "show", "HEAD:main.rs"), selected);
    assert.equal(git(repo, "show", ":main.rs"), selected);
    assert.equal(readFileSync(file, "utf8"), working);
    assert.equal(git(repo, "show", "HEAD:keep"), "base\n");
    assert.equal(git(repo, "show", ":keep"), "already staged\n");
    await command("key cmd-k");
    await command("type keep this draft");
    writeFileSync(join(repo, "later"), "new file");
    await until("find role:checkbox", reply => reply.elements.some(item => item.label === "later"));
    await until("find role:multilinetextinput", reply =>
      reply.elements.some(item => item.focused && item.value === "keep this draft"));
    await command("key cmd-shift-w");
    await click("cancel");
  });
  console.log("PASS  partial commit, detached window, external refresh and draft protection");
}

async function explicitList() {
  const repo = init("chosen-list");
  const file = join(repo, "file.txt");
  const other = join(repo, "other.txt");
  writeFileSync(file, "original\n");
  writeFileSync(other, "original\n");
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "first");
  writeFileSync(file, "reviewed\n");
  writeFileSync(join(repo, ".git/message"), "# only a comment\n");
  git(repo, "config", "commit.template", ".git/message");
  await withWindow(repo, async ({ command, click, ready, until }) => {
    await click("work-name-0");
    await command("key cmd-shift-m");
    await ready("submit");
    await command("type Chosen");
    await click("submit");
    await click("all-Chosen", "right");
    await command('click label:"Commit Changelist…"');
    await command("key cmd-k");
    await command("type selected only");
    await command("key ctrl-m");
    await command("wait 260");
    await command("key enter");
    writeFileSync(other, "later edit\n");
    await until("find role:checkbox", reply => reply.elements.some(row => row.label === "other.txt"));
    await until("find role:multilinetextinput", reply =>
      reply.elements.some(row => row.value === "selected only"));
    await click("commit");
    await until("windows", () => git(repo, "log", "-1", "--format=%s").trim() === "selected only");
    assert.equal(git(repo, "show", "HEAD:file.txt"), "reviewed\n");
    assert.equal(git(repo, "show", "HEAD:other.txt"), "original\n");
    assert.equal(git(repo, "show", ":other.txt"), "original\n");
    assert.equal(readFileSync(other, "utf8"), "later edit\n");
  });
  console.log("PASS  empty templates preserve drafts and a refresh cannot expand an explicit changelist");
}

async function detachedDiscard() {
  const source = init("source-worktree");
  const other = init("other-worktree");
  for (const repo of [source, other]) {
    writeFileSync(join(repo, "same.txt"), "base\n");
    git(repo, "add", "-A");
    git(repo, "commit", "-qm", "base");
    writeFileSync(join(repo, "same.txt"), basename(repo) + "\n");
  }
  await withWindow([source, other], async ({ command, click, ready, until, switchProject }) => {
    const main = await switchProject(source);
    await click("work-name-0", "count=2");
    await click("move-diff");
    const { windows } = await until("windows", reply => reply.windows.length === 3);
    const child = windows.find(win => win.title === "same.txt — " + source);
    assert(child);
    await switchProject(other);
    await click("project-switcher");
    await ready("project-window-" + main);
    await command("target " + child.id);
    await click("discard-hunk");
    await command("target " + main);
    await ready("submit");
    const active = (await command("windows")).windows.find(win => win.id === main);
    assert(active.title.startsWith(basename(source)));
    await click("submit");
    await until("windows", () => readFileSync(join(source, "same.txt"), "utf8") === "base\n");
    assert.equal(readFileSync(join(other, "same.txt"), "utf8"), "other-worktree\n");
  });
  console.log("PASS  a detached discard activates the source worktree before asking for confirmation");
}

async function followWorkingDiff() {
  const repo = init("live-diff");
  const first = join(repo, "a.txt");
  const second = join(repo, "b.txt");
  writeFileSync(first, "first\n");
  writeFileSync(second, "second\n");
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "base");
  writeFileSync(first, "before\n");
  writeFileSync(second, "other\n");
  git(repo, "add", "b.txt");
  const staged = git(repo, "write-tree");
  await withWindow(repo, async ({ command, click, ready, until }) => {
    await click("work-name-0", "count=2");
    await ready("whole-file", "Stage File");
    writeFileSync(first, "first\n");
    await until("find id:whole-file", reply => reply.count === 0);
    writeFileSync(first, "after\n");
    await ready("whole-file", "Stage File");
    await until("find role:label", reply => reply.elements.some(item => item.value === "after"));
    await click("work-name-0", "count=2");
    await click("move-diff");
    const { windows } = await until("windows", reply => reply.windows.length === 2);
    const child = windows.find(win => win.title === "a.txt — " + repo);
    assert(child);
    await command("target " + child.id);
    for (const [key, title] of [["right", "b.txt"], ["left", "a.txt"]]) {
      await command("key ctrl-shift-" + key);
      await until("windows", reply => reply.windows.length === 2 &&
        reply.windows.some(win => win.id === child.id && win.title === title + " — " + repo));
      await ready("whole-file", title === "b.txt" ? "Unstage File" : "Stage File");
    }
    await click("move-diff");
    await until("windows", state => state.windows.length === 1);
  });
  assert.equal(git(repo, "write-tree"), staged);
  console.log("PASS  a clean diff follows new edits and reuses one window across staged and unstaged files");
}

async function conflictedBulkActions() {
  const repo = init("conflict-actions");
  const file = join(repo, "file");
  writeFileSync(file, "base\n");
  git(repo, "add", "file");
  git(repo, "commit", "-qm", "base");
  git(repo, "switch", "-qc", "other");
  writeFileSync(file, "other\n");
  git(repo, "commit", "-qam", "other");
  git(repo, "switch", "-q", "main");
  writeFileSync(file, "main\n");
  git(repo, "commit", "-qam", "main");
  assert.throws(() => git(repo, "merge", "other"));
  writeFileSync(join(repo, "queued"), "staged\n");
  git(repo, "add", "queued");
  writeFileSync(join(repo, "new"), "untracked\n");
  await withWindow(repo, async ({ ready, command }) => {
    await ready("resolve-conflict");
    for (const id of ["stage-all", "unstage-all"]) {
      const { elements } = await command("find id:" + id);
      assert.equal(elements.length, 1);
      assert.equal(elements[0].disabled, true);
    }
  });
  assert.match(git(repo, "status", "--porcelain"), /^UU file\nA  queued\n\?\? new/);
  console.log("PASS  unresolved conflicts disable both bulk staging commands");
}

async function recover(step) {
  const repo = init(step);
  const worktree = join(root, step + "-linked");
  const commit = text => {
    writeFileSync(join(repo, "value.txt"), text + "\n");
    git(repo, "add", "value.txt");
    git(repo, "commit", "-qm", text);
  };
  commit("base");
  git(repo, "switch", "-qc", "topic");
  commit("replayed");
  const before = git(repo, "rev-parse", "HEAD");
  git(repo, "switch", "-q", "main");
  commit("upstream");
  git(repo, "worktree", "add", "-q", worktree, "topic");
  assert.throws(() => git(worktree, "rebase", "-i", "main"));
  assert.match(git(worktree, "status", "--porcelain"), /^UU value.txt/);
  await withWindow(worktree, async ({ click, ready, until }) => {
    await ready("resolve-conflict");
    if (step === "continue") {
      await click("resolve-conflict");
      await click("merge-right");
      await click("merge-resolve");
      await click("submit");
      await click("continue");
    } else {
      await click("abort");
      await click("submit");
    }
    await until("find id:abort", reply => reply.count === 0);
    assert.equal(git(worktree, "symbolic-ref", "--short", "HEAD").trim(), "topic");
    assert.equal(git(worktree, "status", "--porcelain"), "");
    assert.equal(git(worktree, "show", "HEAD:value.txt"), "replayed\n");
    if (step === "continue") {
      assert.equal(git(worktree, "rev-parse", "HEAD^"), git(repo, "rev-parse", "main"));
    } else {
      assert.equal(git(worktree, "rev-parse", "HEAD"), before);
    }
    assert.equal(git(repo, "show", "HEAD:value.txt"), "upstream\n");
  });
  console.log("PASS  " + basename(worktree) + " rebase recovery");
}

async function staleConfirmation() {
  const repo = init("stale");
  const file = join(repo, "main.rs");
  writeFileSync(file, "base\n");
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "first");
  const head = git(repo, "rev-parse", "HEAD");
  writeFileSync(file, "staged\n");
  git(repo, "add", "-A");
  writeFileSync(file, "private\n");
  await withWindow(repo, async ({ click, ready, command, until }) => {
    await click("staged-name-0");
    await command("key cmd-d");
    await ready("hunk-action", "Unstage Hunk 1/1");
    await click("amend");
    await command("key cmd-k cmd-a");
    await command("type edit message");
    await click("commit");
    await ready("submit");
    git(repo, "restore", "--staged", "main.rs");
    await click("submit");
    await until("find id:show-staged", state => state.count === 0);
    await ready("commit");
    assert.equal(git(repo, "rev-parse", "HEAD"), head);
    assert.equal(git(repo, "show", ":main.rs"), "base\n");
    assert.equal(readFileSync(file, "utf8"), "private\n");
  });
  console.log("PASS  a stale amend confirmation cannot commit private edits");
}

async function overlappingPicks() {
  const repo = init("line-picks");
  const file = join(repo, "code.rs");
  const body = Array.from({ length: 18 }, (_, i) => "fn handler_" + i + "() {}\n").join("");
  writeFileSync(file, "fn main() {\n}\n" + body);
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "first");
  const working = "fn main() {\n    let a = 1;\n    let b = 2;\n}\n" + body + "fn extra() {}\n";
  writeFileSync(file, working);
  await withWindow(repo, async ({ click, ready, command, until }) => {
    await click("work-name-0", "count=2");
    await ready("hunk-action", "Stage Hunk 1/2");
    await click("include-part");
    await command("click id:line-1 within=new-gutter");
    await ready("include-part", "Exclude from commit");
    await click("include-part");
    await command("key cmd-k");
    await command("type exclude one line");
    await command("key cmd-enter");
    await until("find id:commit", state => state.elements.some(item => item.disabled) && git(repo, "log", "-1", "--format=%s").trim() === "exclude one line");
    assert.equal(git(repo, "show", "HEAD:code.rs"), "fn main() {\n    let b = 2;\n}\n" + body);
    assert.equal(readFileSync(file, "utf8"), working);
  });
  console.log("PASS  excluding a line overrides the earlier whole-hunk choice");
}

async function mergeCommitMode() {
  const repo = init("merge-mode");
  const file = join(repo,"tracked");
  writeFileSync(file, "original\n");
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "base");
  git(repo, "switch", "-qc", "feature");
  writeFileSync(file, "new\n");
  git(repo, "commit", "-qam", "feature");
  git(repo, "switch", "-q", "main");
  git(repo, "merge", "--no-ff", "--no-commit", "feature");
  await withWindow(repo, async ({ click, ready, command, until }) => {
    await ready("continue");
    await click("staged-name-0", "count=2");
    await ready("hunk-action", "Unstage Hunk 1/1");
    assert.equal((await command("find id:include-part")).count, 0);
    await click("continue");
    await until("find id:abort", state => state.count === 0);
    assert.equal(git(repo, "rev-list", "--parents", "-n", "1", "HEAD").trim().split(" ").length, 3);
  });
  console.log("PASS  in-progress merge never offers a partial commit that Git cannot honor");
}

async function stalePull() {
  const repo = init("pull");
  const remote = join(root, "remote.git");
  git(repo, "init", "--bare", "--template=", "-b", "main", remote);
  git(repo, "remote", "add", "origin", remote);
  writeFileSync(join(repo, "file"), "base\n");
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "base");
  const old = git(repo, "rev-parse", "HEAD");
  git(repo, "branch", "topic");
  git(repo, "commit", "--allow-empty", "-qm", "upstream");
  git(repo, "push", "-qu", "origin", "main");
  git(repo, "reset", "--soft", "topic");
  await withWindow(repo, async ({ click, ready, until }) => {
    await ready("copy-oid");
    await click("pull");
    await ready("submit");
    git(repo, "switch", "-q", "topic");
    await click("submit");
    await until("find id:submit", reply => reply.count === 0);
    await click("branches-panel");
    await ready("ref-actions-refs/heads/topic");
    await ready("copy-oid", old.slice(0, 8));
    assert.equal(git(repo, "symbolic-ref", "--short", "HEAD").trim(), "topic");
    assert.equal(git(repo, "rev-parse", "topic"), old);
    assert.equal(git(repo, "rev-parse", "main"), old);
  });
  console.log("PASS  pending pull cannot update another branch");
}

function pauseHook(repo, name) {
  const hooks = join(repo, ".git/hooks");
  mkdirSync(hooks, { recursive: true });
  const hook = join(hooks, name);
  writeFileSync(hook, [
    "#!/bin/sh", "touch .git/started", "for n in $(seq 1 80); do",
    "  test -e .git/continue && exit 0", "  sleep 0.1", "done", "exit 1", "",
  ].join("\n"));
  chmodSync(hook, 0o700);
  git(repo, "config", "core.hooksPath", hooks);
}

async function delayedIndexSave() {
  const repo = init("index");
  const file = join(repo, "sample.txt");
  writeFileSync(file, "original\n");
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "first");
  writeFileSync(file, "working\n");
  pauseHook(repo, "post-index-change");
  await withWindow(repo, async ({ command, click, ready, until }) => {
    await click("work-name-0", "count=2");
    await click("diff-options");
    await command('click label:"Edit Index in Three Panes"');
    await until("find role:multilinetextinput", reply =>
      reply.elements.some(item => item.focused && item.label === "Staging Area"));
    await command("key cmd-a");
    await command("type index draft");
    await ready("save-index");
    const lock = join(repo, ".git/index.lock");
    writeFileSync(lock, "");
    await command("key cmd-s");
    await ready("save-index");
    assert.equal(git(repo, "show", ":sample.txt"), "original\n");
    rmSync(lock);
    await click("save-index");
    await until("windows", () => existsSync(join(repo, ".git/started")));
    await ready("close-tab-1");
    assert.equal((await command("find role:multilinetextinput")).count, 0);
    await command("key cmd-w");
    assert.equal((await command("find id:submit")).count, 0);
    writeFileSync(join(repo, ".git/continue"), "");
    await until("find id:close-tab-1", reply => reply.count === 0);
    assert.equal(git(repo, "show", "HEAD:sample.txt"), "original\n");
    assert.equal(git(repo, "show", ":sample.txt"), "index draft");
    assert.equal(readFileSync(file, "utf8"), "working\n");
  });
  console.log("PASS  a failed index save retains the draft and a pending save blocks further edits");
}

async function switchDuringCommit() {
  const other = init("other");
  const repo = init("busy");
  const remote = join(root, "busy.git");
  git(repo, "init", "--bare", "--template=", "-b", "main", remote);
  git(repo, "remote", "add", "origin", remote);
  const file = join(repo, "example");
  writeFileSync(file, "before\n");
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "first");
  writeFileSync(file, "after\n");
  pauseHook(repo, "pre-commit");
  await withWindow([other, repo], async ({ command, click, ready, until, switchProject }) => {
    const source = await switchProject(repo);
    await ready("include-0");
    await command("key cmd-k");
    await command("type completed in background");
    await click("commit-push");
    await until("windows", () => existsSync(join(repo, ".git/started")));
    await switchProject(other);
    writeFileSync(join(repo, ".git/continue"), "");
    await until("windows", () => git(repo, "log", "-1", "--format=%s").trim() === "completed in background");
    await command("wait 750");
    assert.equal((await command("find id:submit")).count, 0);
    await command("target " + source);
    assert.equal((await command("find id:submit")).count, 0);
    assert.equal(git(remote, "for-each-ref"), "");
    assert.equal(git(other, "for-each-ref"), "");
  });
  console.log("PASS  switching repositories during commit never opens a push in the next repository");
}

try {
  await launcherRoundTrip();
  await projectWindows();
  await appearancePreview();
  await stagedCommitDuringPreview();
  await treeIndexSelection();
  await treeFolderActions();
  await replacementAfterRemoval();
  await settingsErrors();
  await filteredRollback();
  await customAppearance();
  await partialCommit();
  await followWorkingDiff();
  await conflictedBulkActions();
  await recover("continue");
  await recover("abort");
  await staleConfirmation();
  await overlappingPicks();
  await mergeCommitMode();
  await stalePull();
  await delayedIndexSave();
  await switchDuringCommit();
  await explicitList();
  await detachedDiscard();
} finally {
  rmSync(root, { recursive: true, force: true });
}
