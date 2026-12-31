use super::{Fixture, git, path_str};
use anyhow::{Context, Result, ensure};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

pub(super) fn partial_commit(f: &Fixture) -> Result<()> {
    let repo = f.init("changes")?;
    let file = repo.join("main.rs");
    let original: String = (0..30).map(|i| format!("fn line_{i}() {{}}\n")).collect();
    let selected = original.replace("line_26", "last");
    let working = selected.replace("line_2()", "first()");
    fs::write(&file, &original)?;
    fs::write(repo.join("keep"), "base\n")?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "base"])?;
    fs::write(repo.join("keep"), "already staged\n")?;
    git(&repo, &["add", "keep"])?;
    fs::write(&file, &working)?;

    let mut app = f.open(&[&repo], None)?;
    app.ready("copy-oid")?;
    ensure!(app.ready("include-0")?.checked == Some(false));
    ensure!(app.ready("include-1")?.checked == Some(false));
    app.click_with("work-name-1", "count=2")?;
    ensure!(app.ready("include-file")?.checked == Some(false));
    app.ready_label("hunk-action", "Stage Hunk 1/2")?;
    app.click("next-change")?;
    app.ready_label("hunk-action", "Stage Hunk 2/2")?;
    app.click("include-part")?;
    app.ready_label("include-part", "Exclude from commit")?;
    assert_eq!(git(&repo, &["show", ":main.rs"])?, original);
    app.click("move-diff")?;
    let windows = app
        .until("windows", |state| Ok(state.windows.len() == 2))?
        .windows;
    let title = format!("main.rs — {}", repo.display());
    let child = windows
        .iter()
        .find(|win| win.title == title)
        .context("missing detached main.rs window")?;
    ensure!(!child.visible, "detached main.rs window is visible");
    app.target(child.id)?;
    app.click("switch-diff")?;
    app.click("move-diff")?;
    app.until("windows", |state| Ok(state.windows.len() == 1))?;
    app.target(app.main)?;
    app.ready_label("include-part", "Exclude from commit")?;
    app.command("key cmd-k")?;
    app.command("type native selection")?;
    app.command("key cmd-enter")?;
    app.ready_label("hunk-action", "Stage Hunk 1/1")?;
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%s"])?.trim(),
        "native selection"
    );
    assert_eq!(git(&repo, &["show", "HEAD:main.rs"])?, selected);
    assert_eq!(git(&repo, &["show", ":main.rs"])?, selected);
    assert_eq!(fs::read_to_string(file)?, working);
    assert_eq!(git(&repo, &["show", "HEAD:keep"])?, "base\n");
    assert_eq!(git(&repo, &["show", ":keep"])?, "already staged\n");
    app.command("key cmd-k")?;
    app.command("type keep this draft")?;
    fs::write(repo.join("later"), "new file")?;
    app.until("find role:checkbox", |reply| {
        Ok(reply.elements.iter().any(|item| item.label == "later"))
    })?;
    app.until("find role:multilinetextinput", |reply| {
        Ok(reply
            .elements
            .iter()
            .any(|item| item.focused && item.value == "keep this draft"))
    })?;
    app.command("key cmd-shift-w")?;
    app.click("cancel")?;
    app.finish()?;
    println!("PASS  partial commit, detached window, external refresh and draft protection");
    Ok(())
}

pub(super) fn explicit_list(f: &Fixture) -> Result<()> {
    let repo = f.init("chosen-list")?;
    let file = repo.join("file.txt");
    let other = repo.join("other.txt");
    fs::write(&file, "original\n")?;
    fs::write(&other, "original\n")?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "first"])?;
    fs::write(file, "reviewed\n")?;
    fs::write(repo.join(".git/message"), "# only a comment\n")?;
    git(&repo, &["config", "commit.template", ".git/message"])?;

    let mut app = f.open(&[&repo], None)?;
    app.click("work-name-0")?;
    app.command("key cmd-shift-m")?;
    app.ready("submit")?;
    app.command("type Chosen")?;
    app.click("submit")?;
    app.click_with("all-Chosen", "right")?;
    app.command(r#"click label:"Commit Changelist…""#)?;
    app.command("key cmd-k")?;
    app.command("type selected only")?;
    app.command("key ctrl-m")?;
    app.command("wait 260")?;
    app.command("key enter")?;
    fs::write(&other, "later edit\n")?;
    app.until("find role:checkbox", |reply| {
        Ok(reply.elements.iter().any(|row| row.label == "other.txt"))
    })?;
    app.until("find role:multilinetextinput", |reply| {
        Ok(reply
            .elements
            .iter()
            .any(|row| row.value == "selected only"))
    })?;
    app.click("commit")?;
    app.until("windows", |_| {
        Ok(git(&repo, &["log", "-1", "--format=%s"])?.trim() == "selected only")
    })?;
    assert_eq!(git(&repo, &["show", "HEAD:file.txt"])?, "reviewed\n");
    assert_eq!(git(&repo, &["show", "HEAD:other.txt"])?, "original\n");
    assert_eq!(git(&repo, &["show", ":other.txt"])?, "original\n");
    assert_eq!(fs::read_to_string(other)?, "later edit\n");
    app.finish()?;
    println!(
        "PASS  empty templates preserve drafts and a refresh cannot expand an explicit changelist"
    );
    Ok(())
}

pub(super) fn detached_discard(f: &Fixture) -> Result<()> {
    let source = f.init("source-worktree")?;
    let other = f.init("other-worktree")?;
    for repo in [&source, &other] {
        let file = repo.join("same.txt");
        fs::write(&file, "base\n")?;
        git(repo, &["add", "-A"])?;
        git(repo, &["commit", "-qm", "base"])?;
        let name = repo.file_name().context("missing worktree name")?;
        fs::write(file, format!("{}\n", name.to_string_lossy()))?;
    }

    let mut app = f.open(&[&source, &other], None)?;
    let main = app.switch_project(&source)?;
    app.click_with("work-name-0", "count=2")?;
    app.click("move-diff")?;
    let windows = app
        .until("windows", |reply| Ok(reply.windows.len() == 3))?
        .windows;
    let title = format!("same.txt — {}", source.display());
    let child = windows
        .iter()
        .find(|win| win.title == title)
        .context("missing detached same.txt window")?;
    app.switch_project(&other)?;
    app.click("project-switcher")?;
    app.ready(&format!("project-window-{main}"))?;
    app.target(child.id)?;
    app.click("discard-hunk")?;
    app.target(main)?;
    app.ready("submit")?;
    let windows = app.command("windows")?.windows;
    let active = windows
        .iter()
        .find(|win| win.id == main)
        .context("missing source worktree window")?;
    ensure!(
        active.title.starts_with("source-worktree"),
        "unexpected active window {}",
        active.title
    );
    app.click("submit")?;
    app.until("windows", |_| {
        Ok(fs::read_to_string(source.join("same.txt"))? == "base\n")
    })?;
    assert_eq!(
        fs::read_to_string(other.join("same.txt"))?,
        "other-worktree\n"
    );
    app.finish()?;
    println!(
        "PASS  a detached discard activates the source worktree before asking for confirmation"
    );
    Ok(())
}

pub(super) fn follow_working_diff(f: &Fixture) -> Result<()> {
    let repo = f.init("live-diff")?;
    let first = repo.join("a.txt");
    let second = repo.join("b.txt");
    fs::write(&first, "first\n")?;
    fs::write(&second, "second\n")?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "base"])?;
    fs::write(&first, "before\n")?;
    fs::write(second, "other\n")?;
    git(&repo, &["add", "b.txt"])?;
    let staged = git(&repo, &["write-tree"])?;

    let mut app = f.open(&[&repo], None)?;
    app.click_with("work-name-0", "count=2")?;
    app.ready_label("whole-file", "Stage File")?;
    fs::write(&first, "first\n")?;
    app.absent("whole-file")?;
    fs::write(first, "after\n")?;
    app.ready_label("whole-file", "Stage File")?;
    app.until("find role:label", |reply| {
        Ok(reply.elements.iter().any(|item| item.value == "after"))
    })?;
    app.click_with("work-name-0", "count=2")?;
    app.click("move-diff")?;
    let windows = app
        .until("windows", |reply| Ok(reply.windows.len() == 2))?
        .windows;
    let title = format!("a.txt — {}", repo.display());
    let child = windows
        .iter()
        .find(|win| win.title == title)
        .context("missing detached a.txt window")?;
    app.target(child.id)?;
    for (key, file, action) in [
        ("right", "b.txt", "Unstage File"),
        ("left", "a.txt", "Stage File"),
    ] {
        app.command(format!("key ctrl-shift-{key}"))?;
        let title = format!("{file} — {}", repo.display());
        app.until("windows", |reply| {
            Ok(reply.windows.len() == 2
                && reply
                    .windows
                    .iter()
                    .any(|win| win.id == child.id && win.title == title))
        })?;
        app.ready_label("whole-file", action)?;
    }
    app.click("move-diff")?;
    app.until("windows", |state| Ok(state.windows.len() == 1))?;
    app.finish()?;
    assert_eq!(git(&repo, &["write-tree"])?, staged);
    println!(
        "PASS  a clean diff follows new edits and reuses one window across staged and unstaged files"
    );
    Ok(())
}

pub(super) fn conflicted_bulk_actions(f: &Fixture) -> Result<()> {
    let repo = f.init("conflict-actions")?;
    let file = repo.join("file");
    fs::write(&file, "base\n")?;
    git(&repo, &["add", "file"])?;
    git(&repo, &["commit", "-qm", "base"])?;
    git(&repo, &["switch", "-qc", "other"])?;
    fs::write(&file, "other\n")?;
    git(&repo, &["commit", "-qam", "other"])?;
    git(&repo, &["switch", "-q", "main"])?;
    fs::write(file, "main\n")?;
    git(&repo, &["commit", "-qam", "main"])?;
    ensure!(
        git(&repo, &["merge", "other"]).is_err(),
        "expected a merge conflict"
    );
    fs::write(repo.join("queued"), "staged\n")?;
    git(&repo, &["add", "queued"])?;
    fs::write(repo.join("new"), "untracked\n")?;

    let mut app = f.open(&[&repo], None)?;
    app.ready("resolve-conflict")?;
    for id in ["stage-all", "unstage-all"] {
        let elements = app.command(format!("find id:{id}"))?.elements;
        assert_eq!(elements.len(), 1);
        ensure!(elements[0].disabled, "{id} enabled during conflict");
    }
    app.finish()?;
    let status = git(&repo, &["status", "--porcelain"])?;
    ensure!(
        status.starts_with("UU file\nA  queued\n?? new"),
        "unexpected status {status:?}"
    );
    println!("PASS  unresolved conflicts disable both bulk staging commands");
    Ok(())
}

pub(super) fn recover(f: &Fixture, step: &str) -> Result<()> {
    let repo = f.init(step)?;
    let worktree = f.root.join(format!("{step}-linked"));
    let commit = |text: &str| -> Result<()> {
        fs::write(repo.join("value.txt"), format!("{text}\n"))?;
        git(&repo, &["add", "value.txt"])?;
        git(&repo, &["commit", "-qm", text])?;
        Ok(())
    };
    commit("base")?;
    git(&repo, &["switch", "-qc", "topic"])?;
    commit("replayed")?;
    let before = git(&repo, &["rev-parse", "HEAD"])?;
    git(&repo, &["switch", "-q", "main"])?;
    commit("upstream")?;
    git(
        &repo,
        &["worktree", "add", "-q", path_str(&worktree), "topic"],
    )?;
    ensure!(
        git(&worktree, &["rebase", "-i", "main"]).is_err(),
        "expected a rebase conflict"
    );
    let status = git(&worktree, &["status", "--porcelain"])?;
    ensure!(
        status.starts_with("UU value.txt"),
        "unexpected status {status:?}"
    );

    let mut app = f.open(&[&worktree], None)?;
    app.ready("resolve-conflict")?;
    if step == "continue" {
        app.click("resolve-conflict")?;
        app.click("merge-right")?;
        app.click("merge-resolve")?;
        app.click("submit")?;
        app.click("continue")?;
    } else {
        app.click("abort")?;
        app.click("submit")?;
    }
    app.absent("abort")?;
    assert_eq!(
        git(&worktree, &["symbolic-ref", "--short", "HEAD"])?.trim(),
        "topic"
    );
    assert_eq!(git(&worktree, &["status", "--porcelain"])?, "");
    assert_eq!(git(&worktree, &["show", "HEAD:value.txt"])?, "replayed\n");
    if step == "continue" {
        assert_eq!(
            git(&worktree, &["rev-parse", "HEAD^"])?,
            git(&repo, &["rev-parse", "main"])?
        );
    } else {
        assert_eq!(git(&worktree, &["rev-parse", "HEAD"])?, before);
    }
    assert_eq!(git(&repo, &["show", "HEAD:value.txt"])?, "upstream\n");
    app.finish()?;
    println!("PASS  {step}-linked rebase recovery");
    Ok(())
}

pub(super) fn stale_confirmation(f: &Fixture) -> Result<()> {
    let repo = f.init("stale")?;
    let file = repo.join("main.rs");
    fs::write(&file, "base\n")?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "first"])?;
    let head = git(&repo, &["rev-parse", "HEAD"])?;
    fs::write(&file, "staged\n")?;
    git(&repo, &["add", "-A"])?;
    fs::write(&file, "private\n")?;

    let mut app = f.open(&[&repo], None)?;
    app.click("include-0")?;
    app.click("staged-name-0")?;
    app.command("key cmd-d")?;
    app.ready_label("hunk-action", "Unstage Hunk 1/1")?;
    app.click("amend")?;
    app.command("key cmd-k cmd-a")?;
    app.command("type edit message")?;
    app.click("commit")?;
    app.ready("submit")?;
    git(&repo, &["restore", "--staged", "main.rs"])?;
    app.click("submit")?;
    app.absent("show-staged")?;
    app.ready("commit")?;
    assert_eq!(git(&repo, &["rev-parse", "HEAD"])?, head);
    assert_eq!(git(&repo, &["show", ":main.rs"])?, "base\n");
    assert_eq!(fs::read_to_string(file)?, "private\n");
    app.finish()?;
    println!("PASS  a stale amend confirmation cannot commit private edits");
    Ok(())
}

pub(super) fn overlapping_picks(f: &Fixture) -> Result<()> {
    let repo = f.init("line-picks")?;
    let file = repo.join("code.rs");
    let body: String = (0..18)
        .map(|i| format!("fn handler_{i}() {{}}\n"))
        .collect();
    fs::write(&file, format!("fn main() {{\n}}\n{body}"))?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "first"])?;
    let working =
        format!("fn main() {{\n    let a = 1;\n    let b = 2;\n}}\n{body}fn extra() {{}}\n");
    fs::write(&file, &working)?;

    let mut app = f.open(&[&repo], None)?;
    app.click_with("work-name-0", "count=2")?;
    app.ready_label("hunk-action", "Stage Hunk 1/2")?;
    app.click("include-part")?;
    app.command("click id:line-1 within=new-gutter")?;
    app.ready_label("include-part", "Exclude from commit")?;
    app.click("include-part")?;
    app.command("key cmd-k")?;
    app.command("type exclude one line")?;
    app.command("key cmd-enter")?;
    app.until("find id:commit", |state| {
        Ok(state.elements.iter().any(|item| item.disabled)
            && git(&repo, &["log", "-1", "--format=%s"])?.trim() == "exclude one line")
    })?;
    assert_eq!(
        git(&repo, &["show", "HEAD:code.rs"])?,
        format!("fn main() {{\n    let b = 2;\n}}\n{body}")
    );
    assert_eq!(fs::read_to_string(file)?, working);
    app.finish()?;
    println!("PASS  excluding a line overrides the earlier whole-hunk choice");
    Ok(())
}

pub(super) fn merge_commit_mode(f: &Fixture) -> Result<()> {
    let repo = f.init("merge-mode")?;
    let file = repo.join("tracked");
    fs::write(&file, "original\n")?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "base"])?;
    git(&repo, &["switch", "-qc", "feature"])?;
    fs::write(file, "new\n")?;
    git(&repo, &["commit", "-qam", "feature"])?;
    git(&repo, &["switch", "-q", "main"])?;
    git(&repo, &["merge", "--no-ff", "--no-commit", "feature"])?;

    let mut app = f.open(&[&repo], None)?;
    app.ready("continue")?;
    app.click_with("staged-name-0", "count=2")?;
    app.ready_label("hunk-action", "Unstage Hunk 1/1")?;
    assert_eq!(app.command("find id:include-part")?.count, 0);
    app.click("continue")?;
    app.absent("abort")?;
    let parents = git(&repo, &["rev-list", "--parents", "-n", "1", "HEAD"])?;
    assert_eq!(parents.trim().split(' ').count(), 3);
    app.finish()?;
    println!("PASS  in-progress merge never offers a partial commit that Git cannot honor");
    Ok(())
}

fn add_origin(repo: &Path, remote: &Path) -> Result<()> {
    git(
        repo,
        &[
            "init",
            "--bare",
            "--template=",
            "-b",
            "main",
            path_str(remote),
        ],
    )?;
    git(repo, &["remote", "add", "origin", path_str(remote)])?;
    Ok(())
}

pub(super) fn stale_pull(f: &Fixture) -> Result<()> {
    let repo = f.init("pull")?;
    add_origin(&repo, &f.root.join("remote.git"))?;
    fs::write(repo.join("file"), "base\n")?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "base"])?;
    let old = git(&repo, &["rev-parse", "HEAD"])?;
    git(&repo, &["branch", "topic"])?;
    git(&repo, &["commit", "--allow-empty", "-qm", "upstream"])?;
    git(&repo, &["push", "-qu", "origin", "main"])?;
    git(&repo, &["reset", "--soft", "topic"])?;

    let mut app = f.open(&[&repo], None)?;
    app.ready("copy-oid")?;
    app.click("pull")?;
    app.ready("submit")?;
    git(&repo, &["switch", "-q", "topic"])?;
    app.click("submit")?;
    app.absent("submit")?;
    app.ready("branch-search")?;
    app.ready("ref-actions-refs/heads/topic")?;
    app.ready_label("copy-oid", &old[..8])?;
    assert_eq!(
        git(&repo, &["symbolic-ref", "--short", "HEAD"])?.trim(),
        "topic"
    );
    assert_eq!(git(&repo, &["rev-parse", "topic"])?, old);
    assert_eq!(git(&repo, &["rev-parse", "main"])?, old);
    app.finish()?;
    println!("PASS  pending pull cannot update another branch");
    Ok(())
}

fn pause_hook(repo: &Path, name: &str) -> Result<()> {
    let hooks = repo.join(".git/hooks");
    fs::create_dir_all(&hooks)?;
    symlink(std::env::current_exe()?, hooks.join(name))?;
    git(repo, &["config", "core.hooksPath", path_str(&hooks)])?;
    Ok(())
}

pub(crate) fn pause_git() -> Result<()> {
    fs::write(".git/started", "")?;
    for _ in 0..80 {
        if Path::new(".git/continue").try_exists()? {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    anyhow::bail!("Timed out waiting for the test to resume Git")
}

pub(super) fn delayed_index_save(f: &Fixture) -> Result<()> {
    let repo = f.init("index")?;
    let file = repo.join("sample.txt");
    fs::write(&file, "original\n")?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "first"])?;
    fs::write(&file, "working\n")?;
    pause_hook(&repo, "post-index-change")?;

    let mut app = f.open(&[&repo], None)?;
    app.click_with("work-name-0", "count=2")?;
    app.click("diff-options")?;
    app.command(r#"click label:"Edit Index in Three Panes""#)?;
    app.until("find role:multilinetextinput", |reply| {
        Ok(reply
            .elements
            .iter()
            .any(|item| item.focused && item.label == "Staging Area"))
    })?;
    app.command("key cmd-a")?;
    app.command("type index draft")?;
    app.ready("save-index")?;
    let lock = repo.join(".git/index.lock");
    fs::write(&lock, "")?;
    app.command("key cmd-s")?;
    app.ready("save-index")?;
    assert_eq!(git(&repo, &["show", ":sample.txt"])?, "original\n");
    fs::remove_file(lock)?;
    app.click("save-index")?;
    app.until("windows", |_| Ok(repo.join(".git/started").exists()))?;
    app.ready("close-tab-1")?;
    assert_eq!(app.command("find role:multilinetextinput")?.count, 0);
    app.command("key cmd-w")?;
    assert_eq!(app.command("find id:submit")?.count, 0);
    fs::write(repo.join(".git/continue"), "")?;
    app.absent("close-tab-1")?;
    assert_eq!(git(&repo, &["show", "HEAD:sample.txt"])?, "original\n");
    assert_eq!(git(&repo, &["show", ":sample.txt"])?, "index draft");
    assert_eq!(fs::read_to_string(file)?, "working\n");
    app.finish()?;
    println!("PASS  a failed index save retains the draft and a pending save blocks further edits");
    Ok(())
}

pub(super) fn switch_during_commit(f: &Fixture) -> Result<()> {
    let other = f.init("other")?;
    let repo = f.init("busy")?;
    let remote = f.root.join("busy.git");
    add_origin(&repo, &remote)?;
    let file = repo.join("example");
    fs::write(&file, "before\n")?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "first"])?;
    fs::write(file, "after\n")?;
    pause_hook(&repo, "pre-commit")?;

    let mut app = f.open(&[&other, &repo], None)?;
    let source = app.switch_project(&repo)?;
    app.click("include-0")?;
    app.command("key cmd-k")?;
    app.command("type completed in background")?;
    app.click("commit-push")?;
    app.until("windows", |_| Ok(repo.join(".git/started").exists()))?;
    app.switch_project(&other)?;
    fs::write(repo.join(".git/continue"), "")?;
    app.until("windows", |_| {
        Ok(git(&repo, &["log", "-1", "--format=%s"])?.trim() == "completed in background")
    })?;
    app.command("wait 750")?;
    assert_eq!(app.command("find id:submit")?.count, 0);
    app.target(source)?;
    assert_eq!(app.command("find id:submit")?.count, 0);
    assert_eq!(git(&remote, &["for-each-ref"])?, "");
    assert_eq!(git(&other, &["for-each-ref"])?, "");
    app.finish()?;
    println!(
        "PASS  switching repositories during commit never opens a push in the next repository"
    );
    Ok(())
}
