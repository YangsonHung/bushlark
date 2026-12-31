use super::{Driver, Fixture, git, path_str};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn saved_preferences(settings: &Path) -> Result<Value> {
    let mut config: Value = serde_json::from_slice(&fs::read(settings.join("settings.json"))?)?;
    Ok(config["preferences"].take())
}

fn open_settings(app: &mut Driver) -> Result<u64> {
    let projects = app.command("windows")?.windows;
    app.click("settings")?;
    let reply = app.until("windows", |r| Ok(r.windows.len() == projects.len() + 1))?;
    let panel = reply
        .windows
        .iter()
        .find(|w| !projects.iter().any(|project| project.id == w.id))
        .expect("new settings window");
    ensure!(!panel.visible, "Settings driver window should stay hidden");
    app.target(panel.id)?;
    app.ready("save-settings")?;
    Ok(panel.id)
}

fn return_to_project(app: &mut Driver) -> Result<()> {
    let project = app.main;
    app.until("windows", |r| {
        Ok(r.windows.len() == 1 && r.windows[0].id == project)
    })?;
    app.target(app.main)
}

pub(super) fn appearance_preview(f: &Fixture) -> Result<()> {
    let repo = f.init("appearance")?;
    let settings = f.root.join("appearance-settings");
    fs::create_dir(&settings)?;
    let config = json!({
        "preferences": { "theme": "github-light", "editor_theme": "legacy", "wrap": true, "chinese": true }
    });
    fs::write(settings.join("settings.json"), config.to_string())?;

    let mut app = f.open(&[&repo], Some(&settings))?;
    app.ready("branch")?;
    let saved = saved_preferences(&settings)?;
    assert_eq!(saved["theme"], "light");
    assert_eq!(saved["locale"], "zh-CN");
    assert!(saved.get("chinese").is_none());
    ensure!(
        saved.get("editor_theme").is_none(),
        "Legacy editor_theme was retained"
    );
    open_settings(&mut app)?;
    app.click("settings-link-1")?;
    app.click("settings-back")?;
    app.ready("settings-link-1")?;
    app.click("settings-forward")?;
    app.click("dark-theme")?;
    app.click("cancel-settings")?;
    return_to_project(&mut app)?;
    open_settings(&mut app)?;
    app.click("save-settings")?;
    return_to_project(&mut app)?;
    assert_eq!(saved_preferences(&settings)?["theme"], "light");
    open_settings(&mut app)?;
    app.click("settings-link-1")?;
    app.click("dark-theme")?;
    app.click("save-settings")?;
    return_to_project(&mut app)?;
    let saved = saved_preferences(&settings)?;
    assert_eq!(saved["theme"], "dark");
    assert_eq!(saved["wrap"], true);

    open_settings(&mut app)?;
    app.command("type Deutsch")?;
    app.click("language-select")?;
    app.command("click label:Deutsch")?;
    app.click("settings-pin")?;
    app.ready_label("apply-settings", "Anwenden")?;
    app.click("apply-settings")?;
    app.click("language-select")?;
    app.command("click label:日本語")?;
    app.ready_label("cancel-settings", "キャンセル")?;
    app.click("cancel-settings")?;
    return_to_project(&mut app)?;
    app.ready_label("settings", "Einstellungen  ⌘,")?;
    assert_eq!(saved_preferences(&settings)?["locale"], "de");
    open_settings(&mut app)?;
    app.click("settings-page-4")?;
    app.ready_label("keymap-select", "macOS")?;
    app.click("keymap-select")?;
    app.command(r#"click label:"Sublime Text (macOS)""#)?;
    app.click("apply-settings")?;
    app.click("keymap-select")?;
    app.command("click label:Emacs")?;
    app.click("cancel-settings")?;
    return_to_project(&mut app)?;
    assert_eq!(saved_preferences(&settings)?["keymap"], "sublime-macos");
    app.command("key cmd-p")?;
    app.until("find role:dialog", |reply| Ok(reply.count == 1))?;
    app.command("key escape")?;
    app.until("find role:dialog", |reply| Ok(reply.count == 0))?;
    app.finish()?;

    let mut app = f.open(&[&repo], Some(&settings))?;
    app.ready_label("settings", "Einstellungen  ⌘,")?;
    open_settings(&mut app)?;
    app.ready_label("language-select", "Deutsch")?;
    app.click("settings-page-4")?;
    app.ready_label("keymap-select", "Sublime Text (macOS)")?;
    app.click("keymap-select")?;
    app.command(r#"click label:"VS Code""#)?;
    app.click("save-settings")?;
    return_to_project(&mut app)?;
    assert_eq!(saved_preferences(&settings)?["keymap"], "vscode");
    app.ready("project-root")?;
    app.command("key cmd-b")?;
    app.absent("project-root")?;
    app.command("key cmd-shift-e")?;
    app.ready("project-root")?;
    app.command("key cmd-k cmd-s")?;
    let main = app.main;
    let windows = app.until("windows", |reply| Ok(reply.windows.len() == 2))?;
    let panel = windows.windows.iter().find(|w| w.id != main).unwrap();
    app.target(panel.id)?;
    app.ready_label("keymap-select", "VS Code")?;
    app.command("key cmd-f")?;
    app.command("type Diff")?;
    app.ready("wrap")?;
    app.command("key up")?;
    app.ready("font-5")?;
    app.command("key enter")?;
    app.ready("font-0")?;
    app.command("type Staging")?;
    app.ready_label("staging", "Staging-Bereich verwenden")?;
    app.command("key cmd-w")?;
    return_to_project(&mut app)?;
    app.finish()?;
    println!(
        "PASS  legacy theme and language migrate, search finds translated preferences and Cancel keeps the last Apply after restart"
    );
    Ok(())
}

pub(super) fn staged_commit_during_preview(f: &Fixture) -> Result<()> {
    let settings = f.root.join("staging-settings");
    fs::create_dir(&settings)?;
    fs::write(
        settings.join("settings.json"),
        json!({ "preferences": { "staging": true } }).to_string(),
    )?;
    let other = f.init("settings-owner")?;
    let repo = f.init("staged-work")?;
    for name in ["included", "private"] {
        fs::write(repo.join(name), "base\n")?;
    }
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "base"])?;
    fs::write(repo.join("included"), "next\n")?;
    git(&repo, &["add", "included"])?;
    fs::write(repo.join("private"), "keep local\n")?;

    let mut app = f.open(&[&repo, &other], Some(&settings))?;
    let source = app.switch_project(&repo)?;
    app.ready("staged-name-0")?;
    app.switch_project(&other)?;
    let panel = open_settings(&mut app)?;
    app.click("settings-expand-8")?;
    app.click("settings-page-9")?;
    app.click("staging")?;
    app.target(source)?;
    app.switch_project(&repo)?;
    app.command("key cmd-k")?;
    app.command("type staged only")?;
    app.click("commit")?;
    app.until("windows", |_| {
        Ok(git(&repo, &["log", "-1", "--format=%s"])?.trim() == "staged only")
    })?;
    assert_eq!(git(&repo, &["show", "HEAD:included"])?, "next\n");
    assert_eq!(git(&repo, &["show", "HEAD:private"])?, "base\n");
    assert_eq!(fs::read_to_string(repo.join("private"))?, "keep local\n");
    app.target(panel)?;
    app.click("cancel-settings")?;
    app.finish()?;
    println!(
        "PASS  a pending preference in another window cannot change the source of a staged commit"
    );
    Ok(())
}

pub(super) fn tree_index_selection(f: &Fixture) -> Result<()> {
    let repo = f.init("tree-index")?;
    let settings = f.root.join("tree-index-settings");
    fs::create_dir(&settings)?;
    fs::write(
        settings.join("settings.json"),
        json!({ "preferences": { "staging": true } }).to_string(),
    )?;
    for name in ["a", "b", "c"] {
        fs::write(repo.join(name), "base\n")?;
    }
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "base"])?;
    fs::write(repo.join("a"), "index\n")?;
    git(&repo, &["add", "a"])?;
    fs::write(repo.join("a"), "private\n")?;
    fs::write(repo.join("b"), "next\n")?;
    fs::write(repo.join("c"), "skip\n")?;

    let mut app = f.open(&[&repo], Some(&settings))?;
    app.click("staged-name-0")?;
    app.click_with("work-name-1", "mods=cmd")?;
    app.command("key space")?;
    app.ready("staged-name-1")?;
    assert_eq!(git(&repo, &["show", ":a"])?, "index\n");
    assert_eq!(git(&repo, &["show", ":b"])?, "next\n");
    app.command("key space")?;
    app.command("wait 400")?;
    assert_eq!(git(&repo, &["diff", "--cached", "--name-only"])?, "a\nb\n");
    app.click("work-name-2")?;
    app.click_with("work-name-2", "mods=cmd")?;
    app.command("key cmd-alt-a")?;
    app.command("wait 400")?;
    assert_eq!(git(&repo, &["show", ":c"])?, "base\n");
    app.command("drag id:work-name-2 to role:treeitem label:Staged steps=8")?;
    app.ready("staged-name-2")?;
    assert_eq!(git(&repo, &["show", ":c"])?, "skip\n");
    app.command("drag id:staged-name-2 to role:treeitem label:Unstaged steps=8")?;
    app.ready("work-name-2")?;
    assert_eq!(git(&repo, &["show", ":c"])?, "base\n");
    assert_eq!(git(&repo, &["show", ":a"])?, "index\n");
    app.click("view-options")?;
    app.command(r#"click label:"Use the staging area""#)?;
    app.ready("include-0")?;
    app.click("view-options")?;
    app.command(r#"click label:"Staging State""#)?;
    app.absent("work-name-0")?;
    assert_eq!(app.command("find id:include-0")?.count, 1);
    app.ready("staged-name-0")?;
    assert_eq!(fs::read_to_string(repo.join("a"))?, "private\n");
    app.finish()?;
    println!(
        "PASS  mixed layers, a vanished row and a cancelled selection never stage or unstage other edits"
    );
    Ok(())
}

pub(super) fn changelist_drag(f: &Fixture) -> Result<()> {
    let repo = f.init("changelist-drop")?;
    let settings = f.root.join("changelist-drop-settings");
    fs::create_dir(&settings)?;
    let saved = settings.join("settings.json");
    let key = path_str(&repo);
    let config = json!({"repositories": {(key): {
        "lists": {"Review": [], "Current": []},
        "active_list": "Current",
        "default_files": ["keep.txt", "note.txt"]
    }}});
    fs::write(&saved, config.to_string())?;
    let prefs = || -> Result<Value> {
        let data: Value = serde_json::from_slice(&fs::read(&saved)?)?;
        Ok(data["repositories"][key].clone())
    };
    for file in ["keep.txt", "note.txt"] {
        fs::write(repo.join(file), "base\n")?;
    }
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "base"])?;
    fs::write(repo.join("keep.txt"), "index\n")?;
    git(&repo, &["add", "keep.txt"])?;
    fs::write(repo.join("keep.txt"), "private\n")?;
    fs::write(repo.join("note.txt"), "edit\n")?;
    fs::create_dir(repo.join("extra"))?;
    for file in ["extra/first.rs", "extra/second.rs", "loose.txt"] {
        fs::write(repo.join(file), "new\n")?;
    }
    let index = git(&repo, &["write-tree"])?;
    let mut app = f.open(&[&repo], Some(&settings))?;
    app.ready("project-root")?;
    app.click("files-panel")?;
    app.until("find role:treeitem label:extra", |state| {
        Ok(state.count == 1)
    })?;
    app.command("click role:treeitem label:extra")?;
    app.command("click role:treeitem label:first.rs mods=cmd")?;
    app.command("down role:treeitem label:extra")?;
    app.command("move role:treeitem label:Review")?;
    app.ready_label("changelist-drag", "2 files")?;
    let highlight = app.ready("changelist-target")?.bounds;
    let heading = app.command("find role:treeitem label:Review")?;
    assert_eq!(highlight.y, heading.elements[0].bounds.y);
    app.command("key escape")?;
    app.command("up role:treeitem label:Review")?;
    app.absent("changelist-target")?;
    assert_eq!(git(&repo, &["write-tree"])?, index);
    assert_eq!(prefs()?["lists"]["Review"], json!([]));

    app.command("drag role:treeitem label:extra to role:treeitem label:Review steps=8")?;
    app.until("windows", |_| {
        Ok(prefs()?["lists"]["Review"] == json!(["extra/first.rs", "extra/second.rs"]))
    })?;
    app.command("click role:treeitem label:keep.txt")?;
    app.command("click role:treeitem label:loose.txt mods=cmd")?;
    app.command("down role:treeitem label:loose.txt")?;
    app.command("move role:treeitem label:note.txt")?;
    app.absent("changelist-target")?;
    app.command("move role:treeitem label:first.rs")?;
    app.ready_label("changelist-drag", "2 files")?;
    let heading = app.command("find role:treeitem label:Review")?;
    assert_eq!(
        app.ready("changelist-target")?.bounds.y,
        heading.elements[0].bounds.y
    );
    app.command("up role:treeitem label:first.rs")?;
    app.until("windows", |_| {
        Ok(prefs()?["lists"]["Review"].as_array().unwrap().len() == 4)
    })?;
    assert_eq!(git(&repo, &["show", ":keep.txt"])?, "index\n");
    assert_eq!(fs::read_to_string(repo.join("keep.txt"))?, "private\n");
    assert_eq!(git(&repo, &["show", ":note.txt"])?, "base\n");
    assert_eq!(
        git(&repo, &["diff", "--cached", "--name-only"])?,
        "extra/first.rs\nextra/second.rs\nkeep.txt\nloose.txt\n"
    );
    app.command("click role:treeitem label:loose.txt")?;
    app.command("drag role:treeitem label:loose.txt to role:treeitem label:Changes steps=8")?;
    app.until("windows", |_| {
        Ok(prefs()?["default_files"] == json!(["loose.txt", "note.txt"]))
    })?;
    app.finish()?;
    println!(
        "PASS  changelist drag counts folders once, cancels safely and adds only untracked files"
    );
    Ok(())
}

pub(super) fn change_list_scroll(f: &Fixture) -> Result<()> {
    let repo = f.init("change-list-scroll")?;
    for file in [
        "a",
        "b",
        "c",
        "d",
        "example-with-a-long-name-that-needs-horizontal-scrolling.ts",
    ] {
        fs::write(repo.join(file), "tracked\n")?;
    }
    git(&repo, &["add", "-A"])?;
    fs::write(repo.join("z-last.txt"), "untracked\n")?;

    let mut app = f.open(&[&repo], None)?;
    app.ready("include-0")?;
    let list = app.ready("change-list")?.bounds;
    app.command("scroll id:change-list 0 -1000")?;
    let last = app.ready_label("include-5", "z-last.txt")?.bounds;
    let space = list.y + list.height - (last.y + last.height);
    ensure!(
        space >= 16.,
        "Horizontal scrollbar covers the last checkbox ({space} pt clear)"
    );
    let name = app.ready("work-name-5")?.bounds;
    let track_y = list.y + list.height - 8.;
    app.command(format!(
        "drag {} {track_y} to {} {track_y} steps=6",
        list.x + 50.,
        list.x + 74.
    ))?;
    let moved = app.ready("work-name-5")?.bounds;
    ensure!(
        moved.x < name.x && moved.y == name.y,
        "The horizontal thumb must only scroll sideways"
    );
    app.command("scroll id:change-list 1000 0")?;
    app.click("include-5")?;
    assert_eq!(app.ready("include-5")?.checked, Some(true));
    app.command("scroll id:change-list 0 1000")?;
    app.ready("include-0")?;
    app.finish()?;
    println!("PASS  the last change stays above the horizontal scrollbar and can be checked");
    Ok(())
}

pub(super) fn tree_folder_actions(f: &Fixture) -> Result<()> {
    let repo = f.init("tree-folders")?;
    for dir in ["a", "b"] {
        fs::create_dir(repo.join(dir))?;
    }
    let files = ["a/first", "b/one", "b/two"];
    for path in files {
        fs::write(repo.join(path), "base\n")?;
    }
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "base"])?;
    for path in files {
        fs::write(repo.join(path), "changed\n")?;
    }
    fs::write(repo.join("b/new"), "new\n")?;

    let mut app = f.open(&[&repo], Some(&f.root.join("tree-folder-settings")))?;
    app.click("work-name-0")?;
    app.click_with("work-name-1", "mods=shift")?;
    app.command("key cmd-alt-a")?;
    app.ready("staged-name-1")?;
    assert_eq!(
        git(&repo, &["diff", "--cached", "--name-only"])?,
        "a/first\nb/one\n"
    );
    app.click_with("change-node-3", "right")?;
    app.command(r#"click label:"Unstage""#)?;
    app.ready("work-name-1")?;
    assert_eq!(
        git(&repo, &["diff", "--cached", "--name-only"])?,
        "a/first\n"
    );
    app.ready_label("change-count-3", "2 files")?;
    app.click("include-folder-3")?;
    app.click("collapse-changes")?;
    app.absent("work-name-1")?;
    app.click("expand-changes")?;
    app.ready("work-name-1")?;
    app.absent("preview-diff")?;
    app.click("view-options")?;
    app.command(r#"click label:"Preview Diff""#)?;
    app.click("work-name-1")?;
    app.ready("move-diff")?;
    app.click("work-name-2")?;
    app.ready("close-tab-0")?;
    assert_eq!(app.command("find id:close-tab-1")?.count, 0);
    app.click("collapse-changes")?;
    app.click("locate-change")?;
    app.ready("work-name-2")?;
    app.click("view-options")?;
    app.command(r#"click label:"Preview Diff""#)?;
    app.command("key cmd-k")?;
    app.command("type selected folder")?;
    app.click("commit")?;
    app.until("windows", |_| {
        Ok(git(&repo, &["log", "-1", "--format=%s"])?.trim() == "selected folder")
    })?;
    assert_eq!(
        git(
            &repo,
            &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"]
        )?,
        "b/one\nb/two\n"
    );
    assert_eq!(git(&repo, &["show", ":a/first"])?, "changed\n");
    assert_eq!(fs::read_to_string(repo.join("b/new"))?, "new\n");
    app.finish()?;
    println!(
        "PASS  shift ranges stop at the file, directory checks survive preview and preserve unrelated staged files"
    );
    Ok(())
}

pub(super) fn replacement_after_removal(f: &Fixture) -> Result<()> {
    let repo = f.init("replacement")?;
    let settings = f.root.join("replacement-settings");
    fs::create_dir(&settings)?;
    fs::write(repo.join("old.txt"), "original\n")?;
    git(&repo, &["add", "old.txt"])?;
    git(&repo, &["commit", "-qm", "base"])?;
    git(&repo, &["rm", "--cached", "old.txt"])?;
    fs::write(repo.join("old.txt"), "replacement\n")?;
    let config = json!({
        "preferences": { "mix_untracked": true },
        "repositories": { (path_str(&repo)): { "lists": { "Cleanup": ["old.txt"] } } }
    });
    fs::write(settings.join("settings.json"), config.to_string())?;

    let mut app = f.open(&[&repo], Some(&settings))?;
    app.until("find role:checkbox", |state| {
        let has_cleanup = state.elements.iter().any(|el| el.label == "Cleanup");
        let replacements = state
            .elements
            .iter()
            .filter(|el| el.label == "old.txt")
            .count();
        Ok(has_cleanup && replacements == 2)
    })?;
    app.finish()?;
    println!(
        "PASS  a staged deletion in a changelist does not hide an untracked file with the same path"
    );
    Ok(())
}

pub(super) fn settings_errors(f: &Fixture) -> Result<()> {
    let first = f.init("settings-first")?;
    let second = f.init("settings-second")?;
    let settings = f.root.join("damaged-settings");
    fs::create_dir(&settings)?;
    let file = settings.join("settings.json");
    fs::write(&file, "{")?;
    let mut app = f.open(&[&first, &second], Some(&settings))?;
    app.switch_project(&first)?;
    app.ready("branch")?;
    app.switch_project(&second)?;
    app.ready("branch")?;
    app.finish()?;
    assert_eq!(fs::read_to_string(file)?, "{");
    println!(
        "PASS  invalid settings leave both project windows usable and preserve the original file"
    );
    Ok(())
}

pub(super) fn filtered_rollback(f: &Fixture) -> Result<()> {
    let repo = f.init("filtered-rollback")?;
    fs::create_dir(repo.join("src"))?;
    let first = repo.join("src/one.txt");
    let second = repo.join("src/two.txt");
    fs::write(&first, "base\n")?;
    fs::write(&second, "base\n")?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-qm", "base"])?;
    fs::write(&first, "stashed\n")?;
    git(&repo, &["stash", "push", "-m", "review"])?;
    let stash = git(&repo, &["rev-parse", "refs/stash"])?;
    fs::write(&first, "staged\n")?;
    git(&repo, &["add", "src/one.txt"])?;
    let staged = git(&repo, &["write-tree"])?;
    fs::write(&first, "working\n")?;
    fs::write(&second, "private\n")?;
    let untracked = repo.join("src/new.txt");
    fs::write(&untracked, "local\n")?;

    let mut app = f.open(&[&repo], Some(&f.root.join("filtered-settings")))?;
    app.click("stash-page")?;
    app.ready("stash-menu-0")?;
    app.click("commit-page")?;
    app.click("collapse-changes")?;
    app.absent("find-file")?;
    app.click("view-options")?;
    app.command(r#"click label:"Filter Files…""#)?;
    app.command("type one.txt")?;
    app.ready_label("include-0", "src/one.txt")?;
    app.click("change-node-1")?;
    app.click("rollback-changes")?;
    app.ready_label("submit", "Discard")?;
    app.click("submit")?;
    app.until("windows", |_| Ok(fs::read_to_string(&first)? == "staged\n"))?;
    assert_eq!(git(&repo, &["write-tree"])?, staged);
    assert_eq!(fs::read_to_string(&second)?, "private\n");
    assert_eq!(fs::read_to_string(&untracked)?, "local\n");
    assert_eq!(git(&repo, &["stash", "list", "--format=%H"])?, stash);
    app.click("view-options")?;
    app.command(r#"click label:"Filter Files…""#)?;
    app.absent("include-1")?;
    app.click("expand-changes")?;
    app.ready_label("include-1", "src/two.txt")?;
    app.finish()?;
    println!(
        "PASS  a filtered folder restores only matching unstaged changes and leaves the stash and index intact"
    );
    Ok(())
}

fn edit_color(app: &mut Driver, id: &str, value: &str) -> Result<()> {
    app.click(id)?;
    app.command(r#"click label:"Hex color""#)?;
    app.command("key cmd-a")?;
    app.command(format!("type {value}"))?;
    Ok(())
}

pub(super) fn custom_appearance(f: &Fixture) -> Result<()> {
    let repo = f.init("custom-colors")?;
    let settings = f.root.join("custom-settings");
    let mut app = f.open(&[&repo], Some(&settings))?;
    app.ready("branch")?;
    open_settings(&mut app)?;
    app.click("settings-link-1")?;
    edit_color(&mut app, "color-accent", "#BADHEX")?;
    app.until("find id:save-settings", |state| {
        Ok(state.elements.iter().any(|el| el.disabled))
    })?;
    edit_color(&mut app, "color-accent", "#BC83ED")?;
    edit_color(&mut app, "color-added", "#65DCB2")?;
    app.click("light-theme")?;
    edit_color(&mut app, "color-accent", "#236C57")?;
    app.click("save-settings")?;
    return_to_project(&mut app)?;
    let saved = saved_preferences(&settings)?;
    assert_eq!(saved["dark_colors"]["accent"], 0xbc83ed);
    assert_eq!(saved["dark_colors"]["added"], 0x65dcb2);
    assert_eq!(saved["light_colors"]["accent"], 0x236c57);
    open_settings(&mut app)?;
    app.click("settings-link-1")?;
    app.click("reset-theme")?;
    app.click("cancel-settings")?;
    return_to_project(&mut app)?;
    assert_eq!(
        saved_preferences(&settings)?["light_colors"]["accent"],
        0x236c57
    );
    app.finish()?;

    let mut app = f.open(&[&repo], Some(&settings))?;
    app.ready("branch")?;
    open_settings(&mut app)?;
    app.click("settings-link-1")?;
    let hex = r#"find label:"Hex color""#;
    app.ready("light-theme")?;
    assert_eq!(app.command(hex)?.elements[0].value, "#236C57");
    app.click("dark-theme")?;
    assert_eq!(app.command(hex)?.elements[0].value, "#BC83ED");
    app.click("reset-color")?;
    app.click("save-settings")?;
    return_to_project(&mut app)?;
    let saved = saved_preferences(&settings)?;
    assert_eq!(saved["dark_colors"].get("accent"), Some(&Value::Null));
    assert_eq!(saved["dark_colors"]["added"], 0x65dcb2);
    assert_eq!(saved["light_colors"]["accent"], 0x236c57);
    app.finish()?;
    println!(
        "PASS  light and dark color overrides survive restart, validation, cancellation and single-color reset"
    );
    Ok(())
}
