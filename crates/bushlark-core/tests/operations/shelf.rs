use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

#[test]
fn restoring_one_shelved_file_keeps_the_other_file_and_the_original_shelf() {
    let fixture = Fixture::new();
    let repo = fixture.repo("shelf-files", "main");
    for path in ["a.txt", "b.txt"] {
        commit_file(&repo, path, "base\n", "base");
        fs::write(repo.join(path), "selected\n").unwrap();
    }
    let (session, _) = open("shelf-files", &repo);
    let ids = session
        .read_status()
        .unwrap()
        .files
        .into_iter()
        .map(|file| file.id)
        .collect::<Vec<_>>();
    let preview = session.preview_shelf(&ids).unwrap();
    session.shelve(&preview, "both").unwrap();
    let entry = session.list_shelves().unwrap().remove(0);
    let changes = session
        .stored_changes(bushlark_core::StoredSource::Shelf(entry.clone()))
        .unwrap();
    assert_eq!(changes.paths().collect::<Vec<_>>(), ["a.txt", "b.txt"]);
    session
        .restore_stored_files(&changes, &[false, true])
        .unwrap();
    assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "base\n");
    assert_eq!(
        fs::read_to_string(repo.join("b.txt")).unwrap(),
        "selected\n"
    );
    assert_eq!(session.read_shelf(&entry).unwrap(), preview.patch);
}

#[test]
fn selected_shelf_round_trips_working_bytes_and_keeps_the_index() {
    let fixture = Fixture::new();
    let repo = fixture.repo("source", "main");
    let name = "f*\n.txt";
    commit_file(&repo, name, "base\n", "base");
    commit_file(&repo, "foo\n.txt", "other\n", "other");
    fs::write(repo.join(name), "staged\n").unwrap();
    git(&repo, &["add", "--", name]);
    let edited = "working\r\n中文";
    fs::write(repo.join(name), edited).unwrap();
    fs::write(repo.join("foo\n.txt"), "keep\n").unwrap();
    let (session, _) = open("main", &repo);
    let selected = session
        .read_status()
        .unwrap()
        .files
        .into_iter()
        .find(|entry| entry.path == name)
        .unwrap();
    let preview = session.preview_shelf(&[selected.id]).unwrap();
    assert_eq!(preview.paths, [name]);
    let index = git(&repo, &["ls-files", "--stage", "-z"]);
    session.shelve(&preview, "draft").unwrap();
    assert_eq!(fs::read_to_string(repo.join(name)).unwrap(), "staged\n");
    assert_eq!(
        fs::read_to_string(repo.join("foo\n.txt")).unwrap(),
        "keep\n"
    );
    assert_eq!(git(&repo, &["ls-files", "--stage", "-z"]), index);
    assert!(git(&repo, &["stash", "list"]).is_empty());
    session.close();
    let (session, _) = open("reopened", &repo);
    let shelf = session.list_shelves().unwrap().remove(0);
    assert_eq!(shelf.title, "draft");
    assert_eq!(shelf.file_count, 1);
    assert_eq!(session.read_shelf(&shelf).unwrap(), preview.patch);
    session.rename_shelf(&shelf, "renamed").unwrap();
    assert_eq!(
        session.delete_shelf(&shelf).unwrap_err().code,
        "stale_selection"
    );
    let renamed = session.list_shelves().unwrap().remove(0);
    session.restore_shelf(&renamed, true).unwrap();
    assert_eq!(fs::read_to_string(repo.join(name)).unwrap(), edited);
    assert_eq!(git(&repo, &["ls-files", "--stage", "-z"]), index);
    assert_eq!(
        session.list_shelves().unwrap(),
        std::slice::from_ref(&renamed)
    );
    session.delete_shelf(&renamed).unwrap();
    assert!(session.list_shelves().unwrap().is_empty());
}

#[test]
fn stale_preview_and_failed_restore_preserve_all_files_and_the_shelf() {
    let fixture = Fixture::new();
    let repo = fixture.repo("source", "main");
    commit_file(&repo, "a", "base a\n", "first");
    commit_file(&repo, "b", "base b\n", "second");
    fs::write(repo.join("a"), "changed a\n").unwrap();
    fs::write(repo.join("b"), "changed b\n").unwrap();
    let (session, _) = open("main", &repo);
    let selected: Vec<_> = session
        .read_status()
        .unwrap()
        .files
        .into_iter()
        .map(|file| file.id)
        .collect();
    let preview = session.preview_shelf(&selected).unwrap();
    fs::write(repo.join("b"), "later b\n").unwrap();
    assert_eq!(
        session.shelve(&preview, "stale").unwrap_err().code,
        "stale_selection"
    );
    assert_eq!(fs::read_to_string(repo.join("a")).unwrap(), "changed a\n");
    assert!(session.list_shelves().unwrap().is_empty());
    let preview = session.preview_shelf(&selected).unwrap();
    session.shelve(&preview, "both").unwrap();
    let entry = session.list_shelves().unwrap().remove(0);
    assert_eq!(entry.file_count, 2);
    fs::write(repo.join("b"), "conflict\n").unwrap();
    let index = git(&repo, &["ls-files", "--stage", "-z"]);
    assert!(session.restore_shelf(&entry, false).is_err());
    assert_eq!(session.read_shelf(&entry).unwrap(), preview.patch);
    assert_eq!(git(&repo, &["ls-files", "--stage", "-z"]), index);
    assert_eq!(fs::read_to_string(repo.join("a")).unwrap(), "base a\n");
    assert_eq!(fs::read_to_string(repo.join("b")).unwrap(), "conflict\n");
    fs::write(repo.join("b"), "base b\n").unwrap();
    session.restore_shelf(&entry, false).unwrap();
    assert!(session.list_shelves().unwrap().is_empty());
    assert_eq!(fs::read_to_string(repo.join("a")).unwrap(), "changed a\n");
    assert_eq!(fs::read_to_string(repo.join("b")).unwrap(), "later b\n");
}

#[test]
fn shelf_storage_is_private_to_the_worktree_and_rejects_symlinks() {
    let fixture = Fixture::new();
    let repo = fixture.repo("source", "main");
    commit_file(&repo, "a", "base\n", "root");
    let linked = fixture.0.join("linked");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "--relative-paths",
            "--detach",
            linked.to_str().unwrap(),
            "HEAD",
        ],
    );
    let (session, _) = open("linked", &linked);
    fs::write(linked.join("a"), "draft\n").unwrap();
    let id = session.read_status().unwrap().files.remove(0).id;
    let preview = session.preview_shelf(&[id]).unwrap();
    let dir = PathBuf::from(git(&linked, &["rev-parse", "--absolute-git-dir"]).trim())
        .join("bushlark-shelves");
    let other = fixture.0.join("other");
    fs::create_dir(&other).unwrap();
    symlink(&other, &dir).unwrap();
    assert!(session.shelve(&preview, "blocked").is_err());
    assert_eq!(fs::read_dir(&other).unwrap().count(), 0);
    assert_eq!(fs::read_to_string(linked.join("a")).unwrap(), "draft\n");
    fs::remove_file(&dir).unwrap();
    session.shelve(&preview, "draft").unwrap();
    let shelf = session.list_shelves().unwrap().remove(0);
    let (main, _) = open("main", &repo);
    assert!(main.list_shelves().unwrap().is_empty());
    assert!(main.restore_shelf(&shelf, false).is_err());
    let remove = bushlark_core::RepositoryOperation::RemoveWorktree {
        expected: main.read_repository_info().unwrap().worktrees.remove(1),
    };
    assert_eq!(
        main.perform_operation(remove).unwrap_err().code,
        "action_unavailable"
    );
    assert!(linked.join("a").exists());
    let moved = fixture.0.join("offline");
    fs::rename(&linked, &moved).unwrap();
    let prune = bushlark_core::RepositoryOperation::PruneWorktrees;
    assert_eq!(
        main.perform_operation(prune).unwrap_err().code,
        "action_unavailable"
    );
    fs::rename(moved, &linked).unwrap();
    assert_eq!(session.read_shelf(&shelf).unwrap(), preview.patch);
    assert_eq!(
        fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    let file = dir.join(format!("{}.shelf", shelf.id));
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::remove_file(&file).unwrap();
    symlink(repo.join("a"), &file).unwrap();
    assert!(session.rename_shelf(&shelf, "no").is_err());
    assert_eq!(fs::read_to_string(repo.join("a")).unwrap(), "base\n");
}

#[test]
fn shelving_rejects_lossy_filters_binary_and_index_only_changes() {
    let fixture = Fixture::new();
    let repo = fixture.repo("filters", "main");
    commit_file(&repo, ".gitattributes", "*.txt text eol=lf\n", "attributes");
    commit_file(&repo, "text.txt", "base\n", "text");
    commit_file(&repo, "binary", "base\0", "binary");
    fs::write(repo.join("text.txt"), "draft\r\n").unwrap();
    fs::write(repo.join("binary"), b"new\0binary").unwrap();
    fs::write(repo.join("staged"), "staged").unwrap();
    git(&repo, &["add", "staged"]);
    let index = git(&repo, &["ls-files", "--stage", "-z"]);
    let (session, _) = open("main", &repo);
    let files = session.read_status().unwrap().files;
    assert_eq!(files.len(), 3);
    for file in files {
        assert_eq!(
            session.preview_shelf(&[file.id]).unwrap_err().code,
            "action_unavailable"
        );
    }
    assert!(session.list_shelves().unwrap().is_empty());
    assert_eq!(git(&repo, &["ls-files", "--stage", "-z"]), index);
    assert_eq!(fs::read(repo.join("text.txt")).unwrap(), b"draft\r\n");
    assert_eq!(fs::read(repo.join("binary")).unwrap(), b"new\0binary");
}

#[test]
fn restore_never_moves_a_shelved_change_to_a_matching_block() {
    let fixture = Fixture::new();
    let repo = fixture.repo("repeated", "main");
    let block = (0..10).map(|n| format!("line {n}\n")).collect::<String>();
    let baseline = block.repeat(2);
    commit_file(&repo, "first", "original\n", "original");
    commit_file(&repo, "repeated", &baseline, "repeated");
    let shelved = baseline.replacen("line 4", "saved", 1);
    fs::write(repo.join("first"), "change\n").unwrap();
    fs::write(repo.join("repeated"), &shelved).unwrap();
    let (session, _) = open("repeated", &repo);
    let selected = session
        .read_status()
        .unwrap()
        .files
        .into_iter()
        .map(|file| file.id)
        .collect::<Vec<_>>();
    let preview = session.preview_shelf(&selected).unwrap();
    session.shelve(&preview, "both").unwrap();
    let entry = session.list_shelves().unwrap().remove(0);
    let edited = baseline.replacen("line 4", "local", 1);
    fs::write(repo.join("repeated"), &edited).unwrap();
    let assert_stale = |working: &str| {
        let index = git(&repo, &["ls-files", "--stage", "-z"]);
        assert_eq!(
            session.restore_shelf(&entry, false).unwrap_err().code,
            "stale_selection"
        );
        assert_eq!(session.read_shelf(&entry).unwrap(), preview.patch);
        assert_eq!(git(&repo, &["ls-files", "--stage", "-z"]), index);
        assert_eq!(
            fs::read_to_string(repo.join("first")).unwrap(),
            "original\n"
        );
        assert_eq!(fs::read_to_string(repo.join("repeated")).unwrap(), working);
    };
    assert_stale(&edited);
    git(&repo, &["add", "repeated"]);
    fs::write(repo.join("repeated"), &baseline).unwrap();
    assert_stale(&baseline);
    git(&repo, &["restore", "--staged", "repeated"]);
    session.restore_shelf(&entry, false).unwrap();
    assert_eq!(fs::read_to_string(repo.join("repeated")).unwrap(), shelved);
    assert!(session.list_shelves().unwrap().is_empty());
}
