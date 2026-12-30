use super::{Driver, Fixture, git, path_str};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn saved_preferences(settings: &Path) -> Result<Value> {
    let mut config: Value = serde_json::from_slice(&fs::read(settings.join("settings.json"))?)?;
    Ok(config["preferences"].take())
}

pub(super) fn appearance_preview(f: &Fixture) -> Result<()> {
    let repo = f.init("appearance")?;
    let settings = f.root.join("appearance-settings");
    fs::create_dir(&settings)?;
    let config = json!({
        "preferences": { "theme": "github-light", "editor_theme": "legacy", "wrap": true }
    });
    fs::write(settings.join("settings.json"), config.to_string())?;

    let mut app = f.open(&[&repo], Some(&settings))?;
    app.ready("branch")?;
    let saved = saved_preferences(&settings)?;
    assert_eq!(saved["theme"], "light");
    ensure!(
        saved.get("editor_theme").is_none(),
        "Legacy editor_theme was retained"
    );
    app.click("settings")?;
    app.click("dark-theme")?;
    app.click("cancel-settings")?;
    app.absent("save-settings")?;
    app.click("settings")?;
    app.click("save-settings")?;
    app.absent("save-settings")?;
    assert_eq!(saved_preferences(&settings)?["theme"], "light");
    app.click("settings")?;
    app.click("dark-theme")?;
    app.click("save-settings")?;
    app.absent("save-settings")?;
    let saved = saved_preferences(&settings)?;
    assert_eq!(saved["theme"], "dark");
    assert_eq!(saved["wrap"], true);
    app.finish()?;
    println!(
        "PASS  legacy light preference migrates and cancelling a theme preview keeps the saved appearance"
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
    let owner = app.switch_project(&other)?;
    app.click("settings")?;
    app.click("settings-page-3")?;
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
    app.target(owner)?;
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
    app.click("all-Changes")?;
    app.click("include-folder-3")?;
    app.click("collapse-changes")?;
    app.absent("work-name-1")?;
    app.click("expand-changes")?;
    app.ready("work-name-1")?;
    app.click("preview-diff")?;
    app.click("work-name-1")?;
    app.ready("move-diff")?;
    app.click("work-name-2")?;
    app.ready("close-tab-0")?;
    assert_eq!(app.command("find id:close-tab-1")?.count, 0);
    app.click("collapse-changes")?;
    app.click("locate-change")?;
    app.ready("work-name-2")?;
    app.click("preview-diff")?;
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
    app.click("find-file")?;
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
    app.click("find-file")?;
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
    app.click("settings")?;
    edit_color(&mut app, "color-accent", "#BADHEX")?;
    app.until("find id:save-settings", |state| {
        Ok(state.elements.iter().any(|el| el.disabled))
    })?;
    edit_color(&mut app, "color-accent", "#BC83ED")?;
    edit_color(&mut app, "color-added", "#65DCB2")?;
    app.click("light-theme")?;
    edit_color(&mut app, "color-accent", "#236C57")?;
    app.click("save-settings")?;
    app.absent("save-settings")?;
    let saved = saved_preferences(&settings)?;
    assert_eq!(saved["dark_colors"]["accent"], 0xbc83ed);
    assert_eq!(saved["dark_colors"]["added"], 0x65dcb2);
    assert_eq!(saved["light_colors"]["accent"], 0x236c57);
    app.click("settings")?;
    app.click("reset-theme")?;
    app.click("cancel-settings")?;
    app.absent("save-settings")?;
    assert_eq!(
        saved_preferences(&settings)?["light_colors"]["accent"],
        0x236c57
    );
    app.finish()?;

    let mut app = f.open(&[&repo], Some(&settings))?;
    app.ready("branch")?;
    app.click("settings")?;
    let hex = r#"find label:"Hex color""#;
    app.ready("light-theme")?;
    assert_eq!(app.command(hex)?.elements[0].value, "#236C57");
    app.click("dark-theme")?;
    assert_eq!(app.command(hex)?.elements[0].value, "#BC83ED");
    app.click("reset-color")?;
    app.click("save-settings")?;
    app.absent("save-settings")?;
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
