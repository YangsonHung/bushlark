use super::{Driver, Fixture, git, git_input, path_str};
use anyhow::{Context, Result, ensure};
use serde_json::json;
use std::fs;

fn wait_for_size(app: &mut Driver, width: f64, height: f64) -> Result<()> {
    app.until("windows", |state| {
        let window = &state.windows[0];
        Ok(window.width == width && window.height == height)
    })?;
    Ok(())
}

pub(super) fn launcher_round_trip(f: &Fixture) -> Result<()> {
    let settings = f.root.join("launcher-settings");
    fs::create_dir(&settings)?;
    let last = f.init("keyboard-repository")?;
    let exact = f.init("keyboard")?;
    let mut recent = vec![json!({ "path": exact, "branch": "main" })];
    for i in 1..15 {
        recent.push(json!({ "path": f.root.join(format!("previous-{i}")), "branch": "main" }));
    }
    recent.push(json!({ "path": last, "branch": "main" }));
    fs::write(
        settings.join("settings.json"),
        json!({ "recent": recent }).to_string(),
    )?;

    let mut app = f.open(&[], Some(&settings))?;
    ensure!(
        !app.ready("recent-0")?.selected,
        "A fresh launcher should not highlight a project"
    );
    app.command("key down")?;
    ensure!(
        app.ready("recent-0")?.selected,
        "The first Down must select the first project"
    );
    app.command("resize 880 580")?;
    wait_for_size(&mut app, 880.0, 580.0)?;
    app.command("key end")?;
    app.ready("recent-15")?;
    app.command("key enter")?;
    app.until("windows", |state| {
        Ok(state.windows[0].title.starts_with("keyboard-repository"))
    })?;
    app.command("resize 1280 730")?;
    wait_for_size(&mut app, 1280.0, 730.0)?;
    for open in ["key enter", "click id:recent-0"] {
        app.command("key cmd-shift-w")?;
        wait_for_size(&mut app, 880.0, 580.0)?;
        app.ready("recent-0")?;
        app.command(open)?;
        wait_for_size(&mut app, 1280.0, 730.0)?;
    }
    app.command("key cmd-shift-w")?;
    app.ready("recent-0")?;
    app.command(r#"click label:"Search or paste a path""#)?;
    app.command(format!("type {}", path_str(&exact)))?;
    app.command("key enter")?;
    let opened = app.until("windows", |state| Ok(state.windows[0].title != "Bushlark"))?;
    assert_eq!(opened.windows[0].title, "keyboard — Bushlark");
    app.command("key cmd-shift-w")?;
    app.ready_label("recent-0", "keyboard")?;
    app.command("move id:recent-0")?;
    app.click("forget-0")?;
    app.ready_label("recent-0", "keyboard-repository")?;
    ensure!(
        app.command("windows")?.windows[0].title == "Bushlark",
        "Removing a recent project must not open it"
    );
    app.finish()?;
    println!("PASS  keyboard and single-click opening restore window sizes and prefer exact paths");
    Ok(())
}

pub(super) fn project_windows(f: &Fixture) -> Result<()> {
    let first = f.init("workbench-one")?;
    let recent = f.init("workbench-two")?;
    let settings = f.root.join("window-settings");
    fs::create_dir(&settings)?;
    let nested = first.join("nested");
    fs::create_dir(&nested)?;
    fs::write(
        settings.join("settings.json"),
        json!({ "recent": [{ "path": recent, "branch": "main" }] }).to_string(),
    )?;

    let mut app = f.open(&[&first], Some(&settings))?;
    let main = app.main;
    app.until("windows", |state| {
        Ok(state.windows[0].title.starts_with("workbench-one"))
    })?;
    app.click("project-switcher")?;
    app.command("key enter")?;
    app.ready_label("submit", "Choose Destination…")?;
    app.command("key escape")?;
    app.absent("submit")?;
    app.command("key cmd-shift-w")?;
    app.ready("recent-0")?;
    app.command("key enter")?;
    app.ready("branch")?;
    app.click("project-switcher")?;
    app.command("key t")?;
    app.command("key w")?;
    app.ready_label("project-recent-0", "workbench-two")?;
    app.command("key enter")?;
    app.ready_label("open-new-window", "New Window")?;
    ensure!(
        !recent.join(".bushlark").exists(),
        "The chooser must not create project settings"
    );
    app.click("open-new-window")?;
    let opened = app.until("windows", |state| Ok(state.windows.len() == 2))?;
    ensure!(
        opened.windows.iter().all(|win| !win.visible),
        "Expected both project windows to be hidden"
    );
    let second = app.switch_project(&recent)?;
    assert_ne!(second, main);
    ensure!(recent.join(".bushlark/workspace.json").is_file());
    assert_eq!(git(&recent, &["status", "--porcelain"])?, "");
    app.command("key cmd-k")?;
    app.command("type keep this draft")?;
    assert_eq!(app.switch_project(&first)?, main);
    app.click("project-switcher")?;
    app.click("project-command-3")?;
    let launcher = app.until("windows", |state| {
        Ok(state.windows.iter().any(|win| win.title == "Bushlark"))
    })?;
    let window = launcher
        .windows
        .iter()
        .find(|win| win.title == "Bushlark")
        .context("Missing launcher window")?;
    app.target(window.id)?;
    app.command(r#"click label:"Search or paste a path""#)?;
    app.command(format!("type {}", path_str(&nested)))?;
    app.command("key enter")?;
    app.absent("opening-project")?;
    assert_eq!(app.command("windows")?.windows.len(), 3);
    app.command("key cmd-w")?;
    app.until("windows", |state| Ok(state.windows.len() == 2))?;
    app.target(main)?;
    assert_eq!(app.switch_project(&recent)?, second);
    app.click("project-switcher")?;
    app.command(format!("move id:project-window-{second}"))?;
    app.click(&format!("close-project-{second}"))?;
    app.ready_label("submit", "Close Repository")?;
    app.command("key escape")?;
    app.absent("submit")?;
    app.command("key cmd-shift-w")?;
    app.ready_label("submit", "Close Repository")?;
    app.click("submit")?;
    let remaining = app.until("windows", |state| Ok(state.windows.len() == 1))?;
    assert_eq!(remaining.windows[0].id, main);
    assert_eq!(remaining.windows[0].title, "workbench-one — Bushlark");
    app.target(main)?;
    app.click("project-switcher")?;
    app.command(format!("move id:project-window-{main}"))?;
    app.click(&format!("close-project-{main}"))?;
    app.ready("recent-0")?;
    app.finish()?;
    println!(
        "PASS  project menu opens, filters, reuses and closes independent windows without losing drafts"
    );
    Ok(())
}

pub(super) fn submodule_roots(f: &Fixture) -> Result<()> {
    let parent = f.init("superproject")?;
    for name in ["api", "web"] {
        let child = f.init(&format!("source-{name}"))?;
        fs::write(child.join("README.md"), name)?;
        git(&child, &["add", "README.md"])?;
        git(&child, &["commit", "-qm", name])?;
        git(&child, &["branch", "topic"])?;
        git(
            &parent,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "--",
                path_str(&child),
                name,
            ],
        )?;
        git(&parent.join(name), &["branch", "topic", "origin/topic"])?;
    }
    git(&parent, &["commit", "-qm", "both roots"])?;
    let mut app = f.open(&[&parent], None)?;
    app.ready("scope-head")?;
    app.absent("scope-all")?;
    app.ready("log-root-2").context("initial combined log")?;
    app.click("history-paths")?;
    let api = app.ready_label("filter-root-1", "api")?;
    ensure!(api.selected);
    app.click("filter-root-1")?;
    app.absent("log-root-2")?;
    let filtered = app.ready("filter-root-1")?;
    ensure!(!filtered.selected && api.bounds.y == filtered.bounds.y);
    app.command("key backspace")?;
    app.ready("log-root-2")
        .context("clearing the root filter")?;
    app.click("new-log-tab")?;
    app.click("scope-head")?;
    app.click("tab-log")?;
    app.ready_label("tab-log", "Log: All Repositories")?;
    app.ready("log-root-2").context("restored project tab")?;
    app.ready_label("project-path-0", "api")?;
    app.click("project-path-0")?;
    app.ready_label("project-path-1", "api/README.md")?;
    app.click_with("project-path-1", "count=2")?;
    app.ready_label("repository-root", "api")?;
    app.ready("edit-history")?;
    app.command("key cmd-9")?;
    app.ready("log-root-2")
        .context("returning from the submodule editor")?;
    app.ready_label("ref-1-refs/heads/topic", "topic")?;
    app.click_with("ref-2-refs/heads/topic", "right")?;
    app.command(r#"click label:"Check Out""#)?;
    app.ready_label("repository-root", "web")?;
    app.ready_label("branch", "topic")?;
    assert_eq!(
        git(&parent.join("web"), &["branch", "--show-current"])?,
        "topic\n"
    );
    assert_eq!(
        git(&parent.join("api"), &["branch", "--show-current"])?,
        "main\n"
    );
    assert_eq!(git(&parent, &["branch", "--show-current"])?, "main\n");
    app.command("key cmd-k")?;
    app.command("type keep the web draft")?;
    app.click("ref-1-refs/heads/topic")?;
    app.ready_label("repository-root", "api")?;
    app.command("key cmd-shift-w")?;
    app.ready_label("submit", "Close Repository")?;
    app.command("key escape")?;
    app.finish()?;
    assert_eq!(git(&parent, &["status", "--porcelain"])?, "");
    println!(
        "PASS  a submodule branch menu targets its own repository and protects inactive drafts"
    );
    Ok(())
}

pub(super) fn project_trees(f: &Fixture) -> Result<()> {
    let repo = f.init("project-trees")?;
    git(
        &repo,
        &["config", "user.email", "fixture+current@example.invalid"],
    )?;
    fs::create_dir_all(repo.join("src/nested/child"))?;
    fs::write(repo.join("src/nested/child/example.rs"), "example\n")?;
    fs::write(repo.join("src/lib.rs"), "lib\n")?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "source"])?;
    let base = &git(&repo, &["rev-parse", "HEAD"])?[..8];
    git(&repo, &["branch", "team/feature/topic"])?;
    fs::write(repo.join("README.md"), "readme\n")?;
    git(&repo, &["add", "-A"])?;
    git(
        &repo,
        &[
            "commit",
            "--author=Bushlark Fixture <other@example.invalid>",
            "-qm",
            "docs",
        ],
    )?;
    let head = &git(&repo, &["rev-parse", "HEAD"])?[..8];

    let mut app = f.open(&[&repo], None)?;
    app.ready_label("copy-oid", head)?;
    app.ready("commit-page")?;
    app.ready("branch-search")?;
    app.ready_label("project-path-0", "src")?;
    assert_eq!(app.command("find label:src/nested")?.count, 0);
    app.click("project-path-0")?;
    app.ready_label("project-path-1", "src/nested")?;
    assert_eq!(app.command("find label:src/nested/child")?.count, 0);
    app.click("project-path-1")?;
    app.ready_label("project-path-2", "src/nested/child")?;
    app.click("expand-project")?;
    app.ready_label("project-path-3", "src/nested/child/example.rs")?;
    app.click("collapse-project")?;
    app.until("find label:src/nested", |state| Ok(state.count == 0))?;
    app.command("key x")?;
    app.ready_label("project-path-0", "src/nested/child/example.rs")?;
    app.command("key escape")?;
    app.ready_label("project-path-0", "src")?;

    app.click("hide-project")?;
    app.absent("project-root")?;
    app.ready("commit-page")?;
    app.click("files-panel")?;
    app.ready("project-root")?;
    app.click("hide-branches")?;
    app.absent("branch-search")?;
    app.ready("project-root")?;
    app.click("branches-panel")?;
    let topic = "ref-refs/heads/team/feature/topic";
    app.click("ref-folder-refs/heads/team")?;
    app.click("ref-folder-refs/heads/team/feature")?;
    app.click(topic)?;
    app.ready_label("copy-oid", base)?;
    app.click("new-log-tab")?;
    app.ready_label("copy-oid", head)?;
    app.click("tab-log")?;
    app.ready_label("copy-oid", base)?;
    app.click("close-log-1")?;
    app.absent("tab-log-1")?;
    assert_eq!(git(&repo, &["branch", "--show-current"])?.trim(), "main");
    app.click("ref-folder-refs/heads/team")?;
    app.absent(topic)?;
    app.click("branch-search")?;
    app.command("type feature/topic")?;
    app.ready(topic)?;
    app.command("key cmd-a backspace")?;
    app.absent(topic)?;
    app.click("clear-scope")?;
    app.ready_label("copy-oid", head)?;
    app.click("history-paths")?;
    app.ready("select-path")?;
    app.click("select-path-tree")?;
    app.ready_label("path-item-0", "src")?;
    app.click("path-item-0")?;
    app.ready_label("path-item-1", "src/nested")?;
    app.click("apply-filter")?;
    app.ready_label("copy-oid", base)?;
    app.click("history-user")?;
    app.click("user-me")?;
    app.ready_label("history-user", "User: me")?;
    app.click("clear-paths")?;
    app.ready_label("copy-oid", base)?;
    app.absent("summary-1")?;
    app.ready("clear-user")?;
    app.click("history-user")?;
    app.ready_label("recent-user-0", "me")?;
    app.command("key backspace")?;
    app.ready_label("copy-oid", head)?;
    app.command("resize 800 580")?;
    app.ready("hide-branches")?;
    app.click("hide-branches")?;
    app.ready("project-root")?;
    app.click("inspect")?;
    app.ready_label("copy-oid", head)?;
    app.click("inspect")?;
    app.ready("project-root")?;
    app.ready("commit-page")?;
    app.finish()?;
    println!(
        "PASS  file and branch folders toggle independently and log filters clear one at a time"
    );
    Ok(())
}

pub(super) fn locate_project_file(f: &Fixture) -> Result<()> {
    fn locate(app: &mut Driver) -> Result<()> {
        app.click("project-options")?;
        app.command(r#"move role:menuitem label:"Behavior""#)?;
        app.until(
            r#"find role:menuitem label:"Select Opened File""#,
            |state| Ok(state.count > 0),
        )?;
        app.command(r#"click role:menuitem label:"Select Opened File""#)?;
        Ok(())
    }

    let repo = f.init("locate-file")?;
    let settings = f.root.join("locate-settings");
    fs::create_dir(&settings)?;
    let config = json!({
        "repositories": {
            (path_str(&repo)): {
                "rail": { "groups": [["Commit"], [], ["Project", "Terminal", "Git"]] }
            }
        }
    });
    fs::write(settings.join("settings.json"), config.to_string())?;
    fs::write(repo.join("alpha.txt"), "first")?;
    fs::write(
        repo.join("bravo.png"),
        fs::read(f.project.join("resources/icons/icon.png"))?,
    )?;
    fs::write(repo.join("charlie.txt"), "last")?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "files"])?;

    let mut app = f.open(&[&repo], Some(&settings))?;
    app.ready("copy-oid")?;
    assert_eq!(app.command("find id:project-root")?.count, 0);
    app.click("revision-file-0")?;
    app.command("key cmd-3")?;
    app.command("type bravo.png")?;
    app.command("wait 300")?;
    app.command("key enter")?;
    app.ready("close-tab-0")?;
    app.click("files-panel")?;
    app.ready_label("project-path-0", "alpha.txt")?;
    locate(&mut app)?;
    ensure!(
        app.ready_label("project-path-1", "bravo.png")?.selected,
        "Locate did not select bravo.png"
    );
    app.click("tab-log")?;
    app.click_with("summary-0", "right")?;
    app.command(r#"click label:"Browse Files at Revision""#)?;
    app.ready("reset-tree")?;
    app.click_with("project-path-2", "count=2")?;
    app.ready("close-tab-1")?;
    app.click("project-path-0")?;
    locate(&mut app)?;
    ensure!(
        app.ready_label("project-path-2", "charlie.txt")?.selected,
        "Locate did not select charlie.txt"
    );
    app.finish()?;
    println!(
        "PASS  search works with Project hidden and Locate follows images and historical files"
    );
    Ok(())
}

pub(super) fn log_tab_selection(f: &Fixture) -> Result<()> {
    let repo = f.init("log-tabs")?;
    let mut commits = String::new();
    for timestamp in 1_700_000_000..1_700_000_222 {
        commits.push_str(&format!(
            "commit refs/heads/main\ncommitter Fixture <fixture@example.invalid> {timestamp} +0000\ndata 3\nrow\n\n"
        ));
    }
    git_input(&repo, &["fast-import", "--quiet"], commits.as_bytes())?;
    let first = &git(&repo, &["rev-parse", "HEAD~221"])?[..8];
    let head = &git(&repo, &["rev-parse", "HEAD"])?[..8];

    let mut app = f.open(&[&repo], None)?;
    app.ready_label("copy-oid", head)?;
    app.click("summary-0")?;
    app.command("key end")?;
    app.ready("summary-199")?;
    for _ in 0..20 {
        app.command("wait 100")?;
        app.command("key end")?;
        if app.command("find id:summary-221")?.count != 0 {
            break;
        }
    }
    app.ready_label("copy-oid", first)?;
    app.click("new-log-tab")?;
    app.ready_label("copy-oid", head)?;
    app.click("tab-log")?;
    app.ready_label("copy-oid", first)?;
    app.ready("summary-221")?;
    app.finish()?;
    println!("PASS  switching log tabs restores the exact commit beyond the first page");
    Ok(())
}

pub(super) fn dock_tools(f: &Fixture) -> Result<()> {
    let repo = f.init("tool-layout")?;
    let settings = f.root.join("tool-settings");
    git(&repo, &["commit", "--allow-empty", "-qm", "base"])?;
    let mut app = f.open(&[&repo], Some(&settings))?;
    let folder = app.ready("files-panel")?.bounds;
    let project = app.ready("project-root")?.bounds;
    let changes = app.ready("commit-page")?.bounds;
    app.command("down id:files-panel")?;
    app.command(format!("move {} {}", folder.x + 22., folder.y + 7.))?;
    app.ready_label("dock-hint", "Move to Left Bottom")?;
    let preview = app.ready("dock-preview")?.bounds;
    ensure!(
        preview.y > changes.y && preview.y < project.y && preview.width > project.width,
        "Project drag should tint its lower panel"
    );
    app.command("move id:log-search")?;
    app.absent("dock-preview")?;
    app.absent("dock-hint")?;
    app.command("move id:changes-panel")?;
    app.ready_label("dock-hint", "Swap with Commit")?;
    app.command("key escape")?;
    app.absent("dock-drag")?;
    app.command("up id:changes-panel")?;
    assert_eq!(app.ready("files-panel")?.bounds.y, folder.y);

    app.command("down id:files-panel")?;
    app.command("move id:rail-drop-2")?;
    app.ready_label("dock-hint", "Move to Bottom")?;
    let marker = app.ready("dock-marker")?.bounds;
    app.command("up id:rail-drop-2")?;
    app.absent("dock-preview")?;
    ensure!(
        (app.ready("files-panel")?.bounds.y - marker.y).abs() < 1.,
        "Bottom drop did not match the marker"
    );
    app.command("drag id:files-panel to id:rail-drop-1 steps=8")?;
    app.ready("project-root")?;
    assert_eq!(app.ready("files-panel")?.bounds.y, folder.y);

    app.command("drag id:files-panel to id:rail-drop-0 steps=8")?;
    app.absent("commit-page")?;
    app.command("down id:files-panel")?;
    app.command("move id:rail-drop-1")?;
    app.ready_label("dock-hint", "Move to Left Bottom")?;
    let placeholder = app.ready("dock-marker")?.bounds;
    let point = format!("{} {}", placeholder.x + 15., placeholder.y + 15.);
    app.command(format!("move {point}"))?;
    app.ready_label("dock-hint", "Move to Left Bottom")?;
    app.command(format!("up {point}"))?;
    app.ready("commit-page")?;
    app.ready("project-root")?;
    app.command("drag id:files-panel to id:changes-panel steps=10")?;
    let folder = app.ready("files-panel")?.bounds;
    let commit = app.ready("changes-panel")?.bounds;
    ensure!(
        folder.y < commit.y,
        "Files should be above Changes in the toolbar"
    );
    let project = app.ready("project-root")?.bounds;
    let changes = app.ready("commit-page")?.bounds;
    ensure!(project.y < changes.y, "Project should be above Commit");
    assert_eq!(app.command("find id:terminal-screen")?.count, 0);
    app.finish()?;

    let mut app = f.open(&[&repo], Some(&settings))?;
    let project = app.ready("project-root")?.bounds;
    let changes = app.ready("commit-page")?.bounds;
    ensure!(project.y < changes.y, "Project order was lost on restart");
    app.click("terminal")?;
    let terminal = app.ready("terminal-screen")?.bounds;
    let search = app.ready("log-search")?.bounds;
    ensure!(terminal.y > changes.y, "Terminal should be below Commit");
    ensure!(
        terminal.x < search.x,
        "Terminal should start left of log search"
    );
    ensure!(
        terminal.x + terminal.width > search.x + search.width,
        "Terminal should extend past log search"
    );
    app.command("type export CHECK_DOCK=kept")?;
    app.command("key enter")?;
    app.click("console")?;
    app.ready("git-console")?;
    app.absent("terminal-screen")?;
    app.ready("log-search")?;
    app.command("resize 760 480")?;
    app.command("key cmd-0")?;
    app.ready("commit-page")?;
    app.absent("project-root")?;
    app.click("terminal")?;
    app.ready("terminal-screen")?;
    app.ready("commit-page")?;
    app.command("resize 1220 740")?;
    app.ready("project-root")?;
    app.ready("commit-page")?;
    app.click("terminal-screen")?;
    app.command("type echo $CHECK_DOCK > .git/session && pwd > .git/cwd")?;
    app.command("key enter")?;
    let cwd = repo.join(".git/cwd");
    app.until("windows", |_| {
        Ok(cwd.exists() && !fs::read_to_string(&cwd)?.trim().is_empty())
    })?;
    assert_eq!(fs::canonicalize(fs::read_to_string(&cwd)?.trim())?, repo);
    assert_eq!(
        fs::read_to_string(repo.join(".git/session"))?.trim(),
        "kept"
    );
    app.command("type stty raw -echo && touch .git/ready && dd bs=1 count=4 of=.git/keys 2>/dev/null && stty sane && touch .git/done")?;
    app.command("key enter")?;
    app.until("windows", |_| Ok(repo.join(".git/ready").exists()))?;
    app.command("key tab")?;
    app.command("key shift-tab")?;
    app.until("windows", |_| Ok(repo.join(".git/done").exists()))?;
    assert_eq!(fs::read(repo.join(".git/keys"))?, b"\t\x1b[Z");
    app.command("type exit")?;
    app.command("key enter")?;
    app.click("hide-terminal")?;
    app.click("notifications")?;
    let notifications = app.ready("git-activity")?.bounds;
    ensure!(
        notifications.x > search.x,
        "Activity should be right of log search"
    );
    app.click("hide-activity")?;
    app.finish()?;
    println!("PASS  dock previews, cancellation, grouping, saved order and terminal sessions");
    Ok(())
}
