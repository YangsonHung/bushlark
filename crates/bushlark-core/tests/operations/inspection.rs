use std::os::unix::fs::symlink;

use super::*;

#[test]
fn a_gitlink_revision_patch_requires_an_explicit_index_target() {
    let fixture = Fixture::new();
    let repo = fixture.repo("gitlink-patch", "main");
    let nested = fixture.repo("submodule-patch", "main");
    let version = |name: &str| {
        commit_file(&nested, "content", name, name);
        let oid = git(&nested, &["rev-parse", "HEAD"]).trim().to_owned();
        git(
            &repo,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                "160000",
                &oid,
                "module",
            ],
        );
        git(&repo, &["commit", "-qm", name]);
        oid
    };
    let previous = version("prior");
    let latest = version("latest");
    fs::rename(nested, repo.join("module")).unwrap();
    fs::write(repo.join("module/content"), "private edits").unwrap();
    let (session, _) = open("gitlink-patch", &repo);
    let changes = session
        .stored_changes(bushlark_core::StoredSource::Commit {
            oid: "HEAD".into(),
            reverse: true,
        })
        .unwrap();
    assert_eq!(
        session
            .restore_stored_files(&changes, &[true])
            .unwrap_err()
            .code,
        "action_unavailable"
    );
    assert_eq!(git(&repo, &["rev-parse", ":module"]).trim(), latest);
    session
        .apply_stored_changes(&changes, &[true], true)
        .unwrap();
    assert_eq!(git(&repo, &["rev-parse", ":module"]).trim(), previous);
    assert_eq!(
        git(&repo.join("module"), &["rev-parse", "HEAD"]).trim(),
        latest
    );
    assert_eq!(
        fs::read_to_string(repo.join("module/content")).unwrap(),
        "private edits"
    );
}

#[test]
fn applying_commit_files_checks_both_rename_paths_and_preserves_the_index() {
    use bushlark_core::StoredSource;
    let fixture = Fixture::new();
    let repo = fixture.repo("apply-revision", "main");
    commit_file(&repo, "before", "one\n", "base");
    commit_file(&repo, "unselected", "base\n", "more");
    git(&repo, &["switch", "-c", "feature"]);
    git(&repo, &["mv", "before", "after"]);
    commit_file(&repo, "unselected", "feature\n", "rename");
    let (session, _) = open("applied-files", &repo);
    let reverse = session
        .stored_changes(StoredSource::Commit {
            oid: "feature".into(),
            reverse: true,
        })
        .unwrap();
    let selected = reverse.paths().map(|p| p == "before").collect::<Vec<_>>();
    assert_eq!(selected.len(), 2);
    session.restore_stored_files(&reverse, &selected).unwrap();
    assert_eq!(fs::read_to_string(repo.join("before")).unwrap(), "one\n");
    assert!(!repo.join("after").exists());
    assert_eq!(git(&repo, &["show", ":after"]), "one\n");
    assert_eq!(
        fs::read_to_string(repo.join("unselected")).unwrap(),
        "feature\n"
    );
    fs::remove_file(repo.join("before")).unwrap();
    git(&repo, &["restore", "after"]);
    git(&repo, &["switch", "main"]);
    let forward = session
        .stored_changes(StoredSource::Commit {
            oid: "feature".into(),
            reverse: false,
        })
        .unwrap();
    let selected = forward.paths().map(|p| p == "after").collect::<Vec<_>>();
    fs::write(repo.join("before"), "private\n").unwrap();
    assert!(session.restore_stored_files(&forward, &selected).is_err());
    assert_eq!(
        fs::read_to_string(repo.join("before")).unwrap(),
        "private\n"
    );
    git(&repo, &["restore", "before"]);
    session.restore_stored_files(&forward, &selected).unwrap();
    assert_eq!(fs::read_to_string(repo.join("after")).unwrap(), "one\n");
    assert!(!repo.join("before").exists());
    assert_eq!(git(&repo, &["show", ":before"]), "one\n");
    assert_eq!(
        fs::read_to_string(repo.join("unselected")).unwrap(),
        "base\n"
    );
}

#[test]
fn annotations_follow_quoted_renames_and_align_new_uncommitted_lines() {
    let fixture = Fixture::new();
    let repo = fixture.repo("annotations", "main");
    let before = "旧名\n\\\".txt";
    let after = "new name.txt";
    commit_file(&repo, before, "alpha\nbeta\ngamma\ndelta\n", "original");
    let original = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    git(&repo, &["mv", "--", before, after]);
    fs::write(repo.join(after), "alpha\nnew\ngamma\ndelta\n").unwrap();
    git(&repo, &["commit", "-qam", "rename and edit"]);
    fs::write(repo.join(after), "top\nalpha\nnew\ngamma\ndelta\n").unwrap();
    let (session, _) = open("annotations", &repo);
    let current = session.blame(None, after).unwrap();
    assert!(!current[0].committed());
    assert_eq!(current[1].path, before);
    let previous = current[2].previous.as_ref().unwrap();
    assert_eq!(previous.path, before);
    assert_eq!(previous.oid, original);
    let old = session.blame(Some(&previous.oid), &previous.path).unwrap();
    let pairs = bushlark_core::align_annotations(&old, &current);
    assert_eq!(pairs.len(), 5);
    assert_eq!((pairs[0].left, pairs[0].right), (None, Some(0)));
    assert_eq!((pairs[1].left, pairs[1].right), (Some(0), Some(1)));
    assert!(!pairs[1].changed && pairs[2].changed);
}

#[test]
fn maps_editor_selection_to_committed_lines_after_insertions_and_final_newline() {
    let fixture = Fixture::new();
    let root = fixture.repo("line-history", "main");
    commit_file(&root, "src.txt", "alpha\nomega\n", "base");
    let (session, _) = open("lines", &root);
    let edited = "added\nalpha\nomega\n";
    let eof = edited.len();
    let last = session
        .selected_history_lines("HEAD", "src.txt", edited, eof..eof)
        .unwrap();
    assert_eq!(last, Some((2, 2)));
    assert_eq!(
        session
            .selected_history_lines("HEAD", "src.txt", edited, 0..5)
            .unwrap(),
        None
    );
    let query = HistoryFilters {
        path: Some("src.txt".to_owned()),
        lines: last,
        ..Default::default()
    };
    let page = session
        .read_history_page_with_filters(None, None, Some(&query))
        .unwrap();
    assert_eq!(page.rows[0].summary, "base");
}

#[test]
fn editor_rejects_aliases_and_preserves_newer_disk_content() {
    let fixture = Fixture::new();
    let root = fixture.repo("editor", "main");
    fs::create_dir(root.join("src")).unwrap();
    commit_file(&root, "src/file", "original", "first");
    let (session, _) = open("edit", &root);
    let id = |name| {
        session
            .read_status()
            .unwrap()
            .files
            .into_iter()
            .find(|entry| entry.path == name)
            .unwrap()
            .id
    };
    fs::write(root.join("src/file"), "edited").unwrap();
    let copy = session.working_copy(&id("src/file")).unwrap();
    session.save_working_copy(&copy, "saved").unwrap();
    assert!(session.save_working_copy(&copy, "stale").is_err());
    assert_eq!(fs::read_to_string(root.join("src/file")).unwrap(), "saved");
    fs::rename(root.join("src"), root.join("other")).unwrap();
    symlink("other", root.join("src")).unwrap();
    assert!(session.working_copy(&id("src/file")).is_err());
    fs::hard_link(root.join("other/file"), root.join("hardlink")).unwrap();
    assert!(session.working_copy(&id("hardlink")).is_err());
    assert_eq!(
        fs::read_to_string(root.join("other/file")).unwrap(),
        "saved"
    );
}

#[test]
fn combined_patch_round_trips_untracked_binary_and_rejects_lossy_text() {
    let fixture = Fixture::new();
    let root = fixture.repo("patch", "main");
    let (session, _) = open("patch", &root);
    let bytes = [0, 255, 7, 9];
    fs::write(root.join("new.bin"), bytes).unwrap();
    let patch = session.combined_changes().unwrap();
    assert!(patch.contains("GIT binary patch"));
    fs::remove_file(root.join("new.bin")).unwrap();
    session.apply_patch_text(&patch, false, false).unwrap();
    assert_eq!(fs::read(root.join("new.bin")).unwrap(), bytes);
    fs::write(root.join("other"), b"a\xfeb").unwrap();
    assert_eq!(
        session.combined_changes().unwrap_err().code,
        "invalid_encoding"
    );
}
