use super::*;
use bushlark_core::{ChangeAction::*, ChangeSelection::*, CommitOptions, CommitSource};

fn id(session: &WorktreeSession, path: &str) -> String {
    session
        .read_status()
        .unwrap()
        .files
        .into_iter()
        .find(|entry| entry.path == path)
        .unwrap()
        .id
}

fn commit(source: CommitSource) -> CommitOptions {
    CommitOptions {
        source,
        message: "Record selected".into(),
        amend: false,
        signoff: false,
        author: None,
        checks: Default::default(),
    }
}

#[test]
fn publishing_main_invalidates_an_open_rebase_plan_and_amend_confirmation() {
    let fixture = Fixture::new();
    let repo = fixture.repo("publish", "main");
    commit_file(&repo, "chosen", "public\n", "base");
    let (session, _) = open("publish", &repo);
    let snapshot = session.read_status().unwrap();
    let oid = snapshot.head.oid().unwrap();
    let mut rewrite = session.read_rebase_plan(oid).unwrap();
    rewrite.entries[0].action = bushlark_core::TodoAction::Reword;
    rewrite.entries[0].message = "changed".into();
    let mut options = commit(CommitSource::MessageOnly);
    options.amend = true;
    let amend = session
        .prepare_commit(options, &snapshot.head, &snapshot.files)
        .unwrap();
    git(&repo, &["remote", "add", "team/origin", "."]);
    git(
        &repo,
        &["update-ref", "refs/remotes/origin/feature/main", oid],
    );
    session.read_rebase_plan(oid).unwrap();
    git(&repo, &["update-ref", "refs/remotes/team/origin/main", oid]);
    assert_eq!(
        session.commit_prepared(amend).unwrap_err().code,
        "action_unavailable"
    );
    assert_eq!(
        session.interactive_rebase(&rewrite).unwrap_err().code,
        "action_unavailable"
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]).trim(), oid);
    commit_file(&repo, "new", "private\n", "unpublished");
    let new = session.read_status().unwrap().head;
    assert!(session.read_rebase_plan(new.oid().unwrap()).is_ok());
}

#[test]
fn commit_checks_review_only_the_included_lines_and_bind_the_result() {
    let fixture = Fixture::new();
    let repo = fixture.repo("commit-checks", "main");
    commit_file(&repo, "chosen", "before\n", "base");
    fs::write(repo.join("omit"), "FIXME private  \n").unwrap();
    git(&repo, &["add", "omit"]);
    fs::write(repo.join("chosen"), "first\nTODO visible  \n").unwrap();
    let (session, _) = open("commit-checks", &repo);
    let snapshot = session.read_status().unwrap();
    let mut options = commit(CommitSource::Selected(vec![id(&session, "chosen")]));
    options.checks.whitespace = true;
    options.checks.todos = true;
    let plan = session
        .prepare_commit(options, &snapshot.head, &snapshot.files)
        .unwrap();
    let warnings = plan.warnings.join("\n");
    assert!(warnings.contains("chosen:2:"));
    assert!(warnings.contains("TODO visible"));
    assert!(!warnings.contains("private") && !warnings.contains("omit"));
    fs::write(repo.join("chosen"), "newer\n").unwrap();
    let error = session.commit_prepared(plan).unwrap_err();
    assert_eq!(error.code, "stale_selection");
    assert_eq!(git(&repo, &["show", "HEAD:chosen"]), "before\n");
    assert_eq!(git(&repo, &["show", ":omit"]), "FIXME private  \n");
}

#[test]
fn checked_files_keep_the_index_and_worktree_separate_even_on_initial_commit() {
    let fixture = Fixture::new();
    let repo = fixture.repo("checkbox", "main");
    let (session, _) = open("checkbox", &repo);
    let path = ":(glob)*[x]\n.txt";
    fs::write(repo.join(path), "initial\n").unwrap();
    fs::write(repo.join("other"), "staged\n").unwrap();
    session.update_all(Stage).unwrap();
    session.update_all(Unstage).unwrap();
    assert!(git(&repo, &["ls-files"]).is_empty());
    session.update_file(Stage, &id(&session, "other")).unwrap();
    let untracked = session.read_diff(&id(&session, path)).unwrap();
    assert_eq!(untracked.unstaged_documents.unwrap().after, "initial\n");
    let mut options = commit(CommitSource::Selected(vec![id(&session, path)]));
    options.author = Some("Another Author <author@example.invalid>".into());
    options.signoff = true;
    let oid = session.commit(options).unwrap();
    assert_eq!(oid, git(&repo, &["rev-parse", "HEAD"]).trim());
    let message = git(&repo, &["log", "-1", "--format=%an%n%B"]);
    assert!(message.contains("Another Author"));
    assert!(message.contains("Signed-off-by: Bushlark Fixture"));
    assert_eq!(git(&repo, &["show", &format!("HEAD:{path}")]), "initial\n");
    assert_eq!(git(&repo, &["diff", "--cached", "--name-only"]), "other\n");

    git(&repo, &["mv", "--", path, "renamed"]);
    fs::write(repo.join("renamed"), "unstaged\n").unwrap();
    fs::write(repo.join("new"), "selected\n").unwrap();
    let selection = vec![id(&session, "renamed"), id(&session, "new")];
    session
        .commit(commit(CommitSource::Selected(selection)))
        .unwrap();
    assert_eq!(
        git(&repo, &["ls-tree", "--name-only", "HEAD"]),
        "new\nrenamed\n"
    );
    assert_eq!(git(&repo, &["show", "HEAD:renamed"]), "initial\n");
    assert_eq!(git(&repo, &["show", ":renamed"]), "initial\n");
    assert_eq!(
        fs::read_to_string(repo.join("renamed")).unwrap(),
        "unstaged\n"
    );
    assert_eq!(git(&repo, &["diff", "--cached", "--name-only"]), "other\n");
    let mut amend = commit(CommitSource::Index);
    amend.amend = true;
    session.commit(amend).unwrap();
    assert_eq!(git(&repo, &["rev-list", "--count", "HEAD"]), "2\n");
    assert_eq!(git(&repo, &["show", "HEAD:other"]), "staged\n");
}

#[test]
fn checked_hunks_commit_only_the_index_version_and_keep_omitted_paths() {
    let fixture = Fixture::new();
    let repo = fixture.repo("selected hunks", "main");
    commit_file(&repo, "changed", "base\n", "initial");
    commit_file(&repo, "deleted", "removed\n", "to remove");
    prepare_notes(&repo, "notes");
    fs::write(repo.join("changed"), "working\n").unwrap();
    fs::remove_file(repo.join("deleted")).unwrap();
    fs::write(repo.join("omit"), "staged\n").unwrap();
    git(&repo, &["add", "omit"]);
    fs::write(repo.join("omit"), "later edit\n").unwrap();

    let (session, _) = open("selected hunks", &repo);
    let notes = id(&session, "notes");
    let diff = session.read_diff(&notes).unwrap();
    session.apply_selection(Stage, &diff, Hunk(0)).unwrap();
    let working = fs::read(repo.join("notes")).unwrap();
    let staged = git(&repo, &["show", ":notes"]);
    let selected = vec![notes, id(&session, "changed"), id(&session, "deleted")];
    session
        .commit(commit(CommitSource::Selected(selected)))
        .unwrap();
    assert_eq!(git(&repo, &["show", "HEAD:notes"]), staged);
    assert_eq!(git(&repo, &["show", ":notes"]), staged);
    assert_eq!(fs::read(repo.join("notes")).unwrap(), working);
    assert_eq!(git(&repo, &["show", "HEAD:changed"]), "working\n");
    assert!(git(&repo, &["ls-tree", "HEAD", "deleted"]).is_empty());
    assert_eq!(git(&repo, &["diff", "--cached", "--name-only"]), "omit\n");
    assert_eq!(git(&repo, &["show", ":omit"]), "staged\n");
    assert_eq!(
        fs::read_to_string(repo.join("omit")).unwrap(),
        "later edit\n"
    );
    assert!(git(&repo, &["diff", "--", "notes"]).contains("+other line"));
}

#[test]
fn selected_untracked_file_does_not_overwrite_a_staged_deletion() {
    let fixture = Fixture::new();
    let repo = fixture.repo("staged deletion", "main");
    commit_file(&repo, "file", "tracked\n", "root");
    git(&repo, &["rm", "--cached", "file"]);
    fs::write(repo.join("file"), "new work\n").unwrap();
    let (session, _) = open("delete", &repo);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let untracked = session
        .read_status()
        .unwrap()
        .files
        .into_iter()
        .find(|entry| entry.worktree_status == '?')
        .unwrap();
    let result = session.commit(commit(CommitSource::Selected(vec![untracked.id])));
    assert!(result.is_err());
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    assert!(git(&repo, &["ls-files"]).is_empty());
    assert_eq!(fs::read_to_string(repo.join("file")).unwrap(), "new work\n");
}

#[test]
fn a_rejected_selected_commit_keeps_all_unselected_changes() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let repo = fixture.repo("hooks", "main");
    prepare_notes(&repo, "notes");
    fs::write(repo.join("extra"), "another\n").unwrap();
    let hooks = repo.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    git(
        &repo,
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
    );
    let hook = hooks.join("pre-commit");
    fs::write(&hook, "#!/bin/sh\necho blocked >&2\nexit 1\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o700)).unwrap();
    let (session, _) = open("hooks", &repo);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let index = git(&repo, &["write-tree"]);
    let working = git(&repo, &["diff"]);
    let selected = commit(CommitSource::Selected(vec![id(&session, "extra")]));
    assert!(
        session
            .commit(selected)
            .unwrap_err()
            .message
            .contains("blocked")
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&repo, &["write-tree"]), index);
    assert_eq!(git(&repo, &["diff"]), working);
    assert_eq!(fs::read_to_string(repo.join("extra")).unwrap(), "another\n");
}

#[test]
fn batch_index_updates_validate_every_file_and_use_literal_paths() {
    let fixture = Fixture::new();
    let repo = fixture.repo("batch index", "main");
    fs::create_dir(repo.join("src")).unwrap();
    commit_file(&repo, "src/a[1]", "base\n", "base");
    fs::write(repo.join("src/a[1]"), "edit\n").unwrap();
    fs::write(repo.join("src/a1"), "unselected\n").unwrap();
    fs::write(repo.join("src/*"), "new\n").unwrap();
    fs::write(repo.join("other"), "staged\n").unwrap();
    git(&repo, &["add", "other"]);
    let (session, _) = open("batch", &repo);
    let ids = [id(&session, "src/a[1]"), id(&session, "src/*")];
    let index = git(&repo, &["write-tree"]);
    fs::remove_file(repo.join("src/*")).unwrap();
    assert_eq!(
        session.update_files(Stage, &ids).unwrap_err().code,
        "stale_selection"
    );
    assert_eq!(git(&repo, &["write-tree"]), index);

    fs::write(repo.join("src/*"), "new\n").unwrap();
    session.update_files(Stage, &ids).unwrap();
    assert_eq!(git(&repo, &["show", ":src/a[1]"]), "edit\n");
    assert_eq!(git(&repo, &["show", ":src/*"]), "new\n");
    assert_eq!(git(&repo, &["ls-files", "src/a1"]), "");
    let staged = git(&repo, &["write-tree"]);
    assert!(session.update_files(Unstage, &ids).is_err());
    assert_eq!(git(&repo, &["write-tree"]), staged);
    let staged_ids = [id(&session, "src/a[1]"), id(&session, "src/*")];
    session.update_files(Unstage, &staged_ids).unwrap();
    assert_eq!(git(&repo, &["write-tree"]), index);
    assert_eq!(fs::read_to_string(repo.join("src/a[1]")).unwrap(), "edit\n");
    assert_eq!(fs::read_to_string(repo.join("src/*")).unwrap(), "new\n");
}

#[test]
fn batch_discard_rechecks_every_patch_and_restores_only_from_the_index() {
    let fixture = Fixture::new();
    let repo = fixture.repo("batch discard", "main");
    commit_file(&repo, "a[1]", "base\n", "base");
    commit_file(&repo, "a1", "base\n", "neighbor");
    commit_file(&repo, "b", "base\n", "second");
    fs::write(repo.join("a[1]"), "staged\n").unwrap();
    git(&repo, &["add", "a[1]"]);
    let index = git(&repo, &["write-tree"]);
    fs::write(repo.join("a[1]"), "working\n").unwrap();
    fs::write(repo.join("a1"), "unselected\n").unwrap();
    fs::write(repo.join("b"), "edit\n").unwrap();
    fs::write(repo.join("new"), "untracked\n").unwrap();
    let (session, _) = open("batch", &repo);
    let ids = [id(&session, "a[1]"), id(&session, "b")];
    assert!(
        session
            .preview_discard(&[ids[0].clone(), id(&session, "new")])
            .is_err()
    );
    let preview = session.preview_discard(&ids).unwrap();
    assert_eq!(preview.paths, ["a[1]", "b"]);
    fs::write(repo.join("b"), "later\n").unwrap();
    assert_eq!(
        session.discard_files(&preview).unwrap_err().code,
        "stale_selection"
    );
    assert_eq!(fs::read_to_string(repo.join("a[1]")).unwrap(), "working\n");
    assert_eq!(fs::read_to_string(repo.join("b")).unwrap(), "later\n");

    fs::remove_file(repo.join("b")).unwrap();
    let deleted = session.preview_discard(&ids).unwrap();
    fs::create_dir(repo.join("b")).unwrap();
    assert!(session.discard_files(&deleted).is_err());
    assert_eq!(fs::read_to_string(repo.join("a[1]")).unwrap(), "working\n");
    fs::remove_dir(repo.join("b")).unwrap();
    session.discard_files(&deleted).unwrap();
    assert_eq!(git(&repo, &["write-tree"]), index);
    assert_eq!(fs::read_to_string(repo.join("a[1]")).unwrap(), "staged\n");
    assert_eq!(fs::read_to_string(repo.join("a1")).unwrap(), "unselected\n");
    assert_eq!(fs::read_to_string(repo.join("b")).unwrap(), "base\n");
    assert_eq!(fs::read_to_string(repo.join("new")).unwrap(), "untracked\n");
}

#[test]
fn selecting_a_hunk_survives_opening_another_file_and_checks_stale_discards() {
    let fixture = Fixture::new();
    let repo = fixture.repo("hunk", "main");
    let lines = prepare_notes(&repo, "notes");
    fs::write(repo.join("other"), "untracked\n").unwrap();
    let (session, _) = open("hunk", &repo);
    let file = id(&session, "notes");
    let first = session.read_diff(&file).unwrap();
    let other = session.read_diff(&id(&session, "other")).unwrap();
    assert!(session.discard_file(&other).is_err());
    session.apply_selection(Stage, &first, Hunk(0)).unwrap();
    let staged = session.read_diff(&file).unwrap();
    assert_eq!(staged.hunks(true).len(), 2);
    session.apply_selection(Unstage, &staged, Hunk(1)).unwrap();
    assert!(!git(&repo, &["show", ":notes"]).contains("selected line"));
    let current = session.read_diff(&file).unwrap();
    session.apply_selection(Discard, &current, Hunk(1)).unwrap();
    let edited = fs::read_to_string(repo.join("notes")).unwrap();
    assert!(edited.contains("selected line"));
    assert!(!edited.contains("other line"));
    assert!(session.discard_file(&current).is_err());
    assert!(session.apply_selection(Discard, &current, Hunk(0)).is_err());
    assert_eq!(fs::read_to_string(repo.join("notes")).unwrap(), edited);
    write_notes(&repo, "notes", &lines);
    session.discard_file(&current).unwrap();
    assert_eq!(
        fs::read_to_string(repo.join("notes")).unwrap(),
        git(&repo, &["show", ":notes"])
    );
}

#[test]
fn selective_line_edits_preserve_omitted_changes_on_both_sides() {
    let fixture = Fixture::new();
    let repo = fixture.repo("lines", "main");
    let before = "top\nold1\nold2\nend";
    let after = "top\nnew1\nnew2\nend";
    commit_file(&repo, "file", before, "root");
    fs::write(repo.join("file"), after).unwrap();
    let (session, _) = open("lines", &repo);
    let file = id(&session, "file");
    let apply = |action, old, start| {
        let view = session.read_diff(&file).unwrap();
        session
            .apply_selection(
                action,
                &view,
                Lines {
                    old,
                    start,
                    end: start,
                },
            )
            .unwrap();
    };
    apply(Stage, true, 2);
    assert_eq!(git(&repo, &["show", ":file"]), "top\nold2\nend");
    apply(Stage, false, 2);
    assert_eq!(git(&repo, &["show", ":file"]), "top\nold2\nnew1\nend");
    apply(Unstage, false, 3);
    assert_eq!(git(&repo, &["show", ":file"]), "top\nold2\nend");
    apply(Discard, false, 3);
    assert_eq!(
        fs::read_to_string(repo.join("file")).unwrap(),
        "top\nnew1\nend"
    );
    assert_eq!(git(&repo, &["show", ":file"]), "top\nold2\nend");
    assert_eq!(git(&repo, &["show", "HEAD:file"]), before);
}

#[test]
fn discard_keeps_untracked_and_ignored_files_in_a_replacement_directory() {
    let fixture = Fixture::new();
    let repo = fixture.repo("discard directory", "main");
    commit_file(&repo, "f", "tracked\n", "root");
    fs::remove_file(repo.join("f")).unwrap();
    fs::create_dir(repo.join("f")).unwrap();
    fs::write(repo.join(".gitignore"), "f/ignored\n").unwrap();
    fs::write(repo.join("f/ignored"), "ignored\n").unwrap();
    fs::write(repo.join("f/x"), "untracked\n").unwrap();
    let (session, _) = open("replace", &repo);
    let diff = session.read_diff(&id(&session, "f")).unwrap();
    assert!(session.discard_file(&diff).is_err());
    assert_eq!(fs::read_to_string(repo.join("f/x")).unwrap(), "untracked\n");
    assert_eq!(
        fs::read_to_string(repo.join("f/ignored")).unwrap(),
        "ignored\n"
    );
}

#[test]
fn stage_and_commit_do_not_evict_the_staged_file_blocking_the_selected_path() {
    let fixture = Fixture::new();
    for (tracked, replacement) in [("f", "f/x"), ("f/x", "f")] {
        let repo = fixture.repo(replacement.replace('/', "_").as_str(), "main");
        if tracked == "f/x" {
            fs::create_dir(repo.join("f")).unwrap();
        }
        commit_file(&repo, tracked, "base\n", "root");
        fs::write(repo.join(tracked), "staged only\n").unwrap();
        git(&repo, &["add", tracked]);
        fs::remove_file(repo.join(tracked)).unwrap();
        if tracked == "f" {
            fs::create_dir(repo.join("f")).unwrap();
        } else {
            fs::remove_dir(repo.join("f")).unwrap();
        }
        fs::write(repo.join(replacement), "untracked\n").unwrap();
        let (session, _) = open("stage replacement", &repo);
        let selected = id(&session, replacement);
        let head = git(&repo, &["rev-parse", "HEAD"]);
        assert!(session.update_file(Stage, &selected).is_err());
        assert!(
            session
                .commit(commit(CommitSource::Selected(vec![selected])))
                .is_err()
        );
        assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
        assert_eq!(
            git(&repo, &["show", &format!(":{tracked}")]),
            "staged only\n"
        );
        assert_eq!(
            fs::read_to_string(repo.join(replacement)).unwrap(),
            "untracked\n"
        );
        let removed = id(&session, tracked);
        assert!(
            session
                .discard_file(&session.read_diff(&removed).unwrap())
                .is_err()
        );
        assert_eq!(
            fs::read_to_string(repo.join(replacement)).unwrap(),
            "untracked\n"
        );

        git(&repo, &["add", "-A"]);
        fs::write(repo.join(replacement), "later edit\n").unwrap();
        let deleted = id(&session, tracked);
        assert!(session.update_file(Unstage, &deleted).is_err());
        assert_eq!(
            git(&repo, &["show", &format!(":{replacement}")]),
            "untracked\n"
        );
        assert_eq!(
            fs::read_to_string(repo.join(replacement)).unwrap(),
            "later edit\n"
        );
    }
}

#[test]
fn unstaging_a_rename_cannot_drop_a_staged_child_of_the_original_name() {
    let fixture = Fixture::new();
    let repo = fixture.repo("unstage replacement", "main");
    commit_file(&repo, "f", "base\n", "root");
    git(&repo, &["mv", "f", "moved"]);
    fs::create_dir(repo.join("f")).unwrap();
    fs::write(repo.join("f/x"), "staged only\n").unwrap();
    git(&repo, &["add", "-A"]);
    fs::write(repo.join("f/x"), "later edit\n").unwrap();
    let (session, _) = open("unstage replacement", &repo);
    let renamed = id(&session, "moved");
    assert!(session.update_file(Unstage, &renamed).is_err());
    assert_eq!(git(&repo, &["show", ":f/x"]), "staged only\n");
    assert_eq!(
        fs::read_to_string(repo.join("f/x")).unwrap(),
        "later edit\n"
    );
}

#[test]
fn direct_partial_commit_maps_worktree_hunks_to_head_without_moving_repeated_context() {
    use bushlark_core::FilePart;
    let fixture = Fixture::new();
    let repo = fixture.repo("mixed hunks", "main");
    let mut head: Vec<_> = (1..=80).map(|i| format!("line {i}")).collect();
    for i in 30..38 {
        head[i + 10] = head[i].clone();
    }
    let text = |lines: &[String]| format!("{}\n", lines.join("\n"));
    commit_file(&repo, "notes", &text(&head), "initial");
    let mut index = head.clone();
    index.splice(3..3, (1..=10).map(|i| format!("staged A {i}")));
    index[23] = "staged B".into();
    write_notes(&repo, "notes", &index);
    git(&repo, &["add", "notes"]);
    let mut working = index.clone();
    working[43] = "commit C".into();
    working[70] = "leave D".into();
    write_notes(&repo, "notes", &working);
    let (session, _) = open("mixed", &repo);
    let notes = id(&session, "notes");
    let part = |staged| FilePart {
        diff: Arc::new(session.read_diff(&notes).unwrap()),
        staged,
        selections: vec![Hunk(0)],
    };
    let work = part(false);
    assert_eq!(work.diff.hunks(false).len(), 2);
    assert_eq!(work.diff.hunks(true).len(), 2);
    session
        .commit(commit(CommitSource::Partial {
            files: vec![],
            parts: vec![work],
        }))
        .unwrap();
    head[33] = "commit C".into();
    index[43] = "commit C".into();
    assert_eq!(git(&repo, &["show", "HEAD:notes"]), text(&head));
    assert_eq!(git(&repo, &["show", ":notes"]), text(&index));
    assert_eq!(
        fs::read_to_string(repo.join("notes")).unwrap(),
        text(&working)
    );

    session
        .commit(commit(CommitSource::Partial {
            files: vec![],
            parts: vec![part(true)],
        }))
        .unwrap();
    head.splice(3..3, (1..=10).map(|i| format!("staged A {i}")));
    assert_eq!(git(&repo, &["show", "HEAD:notes"]), text(&head));
    assert_eq!(git(&repo, &["show", ":notes"]), text(&index));
    assert_eq!(
        fs::read_to_string(repo.join("notes")).unwrap(),
        text(&working)
    );
}

#[test]
fn direct_line_selection_includes_whole_files_but_no_other_changes() {
    use bushlark_core::FilePart;
    let fixture = Fixture::new();
    let repo = fixture.repo("partial lines", "main");
    commit_file(&repo, "lines", "top\nold\nbottom\n", "initial");
    let edited = "top\nnew\nbottom\nexcluded\n";
    fs::write(repo.join("lines"), edited).unwrap();
    fs::write(repo.join("other"), "whole\n").unwrap();
    let (session, _) = open("lines", &repo);
    let diff = Arc::new(session.read_diff(&id(&session, "lines")).unwrap());
    let parts = vec![FilePart {
        diff,
        staged: false,
        selections: vec![
            Lines {
                old: true,
                start: 2,
                end: 2,
            },
            Lines {
                old: false,
                start: 2,
                end: 2,
            },
        ],
    }];
    session
        .commit(commit(CommitSource::Partial {
            files: vec![id(&session, "other")],
            parts,
        }))
        .unwrap();
    assert_eq!(git(&repo, &["show", "HEAD:other"]), "whole\n");
    assert_eq!(git(&repo, &["show", "HEAD:lines"]), "top\nnew\nbottom\n");
    assert!(git(&repo, &["diff", "--cached"]).is_empty());
    assert_eq!(fs::read_to_string(repo.join("lines")).unwrap(), edited);
}

#[test]
fn partial_commits_reject_conflicting_stale_or_invalid_choices_before_writing() {
    use bushlark_core::FilePart;
    let fixture = Fixture::new();
    let repo = fixture.repo("invalid parts", "main");
    let mut lines = prepare_notes(&repo, "notes");
    let (session, _) = open("invalid", &repo);
    let file = id(&session, "notes");
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let index = git(&repo, &["write-tree"]);
    let mut part = FilePart {
        diff: Arc::new(session.read_diff(&file).unwrap()),
        staged: false,
        selections: vec![Hunk(0)],
    };
    let rejected = |whole: Vec<String>, selected: &FilePart| {
        session
            .commit(commit(CommitSource::Partial {
                files: whole,
                parts: vec![selected.clone()],
            }))
            .unwrap_err()
            .code
    };
    assert_eq!(rejected(vec![file.clone()], &part), "stale_selection");
    part.selections.push(Hunk(99));
    assert_eq!(rejected(vec![], &part), "invalid_request");
    part.selections.pop();
    lines[3] = "overwrites staged line".into();
    write_notes(&repo, "notes", &lines);
    assert_eq!(rejected(vec![], &part), "stale_selection");
    part.diff = Arc::new(session.read_diff(&file).unwrap());
    assert_eq!(rejected(vec![], &part), "dependent_selection");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&repo, &["write-tree"]), index);
    assert_eq!(
        fs::read_to_string(repo.join("notes")).unwrap(),
        format!("{}\n", lines.join("\n"))
    );
}

#[test]
fn message_only_amend_excludes_all_staged_and_unstaged_work() {
    let fixture = Fixture::new();
    let repo = fixture.repo("message only", "main");
    prepare_notes(&repo, "notes");
    let (session, _) = open("amend", &repo);
    let tree = git(&repo, &["rev-parse", "HEAD^{tree}"]);
    let index = git(&repo, &["write-tree"]);
    let working = fs::read(repo.join("notes")).unwrap();
    let mut options = commit(CommitSource::MessageOnly);
    assert!(session.commit(options.clone()).is_err());
    options.amend = true;
    options.message = "Only the message".into();
    session.commit(options).unwrap();
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%s"]),
        "Only the message\n"
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD^{tree}"]), tree);
    assert_eq!(git(&repo, &["write-tree"]), index);
    assert_eq!(fs::read(repo.join("notes")).unwrap(), working);
}

#[test]
fn amend_confirmation_does_not_fall_back_to_private_worktree_changes() {
    let fixture = Fixture::new();
    let repo = fixture.repo("amend layers", "main");
    commit_file(&repo, "notes", "initial\n", "root");
    fs::write(repo.join("notes"), "public\n").unwrap();
    git(&repo, &["add", "notes"]);
    fs::write(repo.join("notes"), "private\n").unwrap();
    let (session, _) = open("layers", &repo);
    let displayed = session.read_status().unwrap();
    let file = displayed.files[0].id.clone();
    let mut options = commit(CommitSource::Selected(vec![file.clone()]));
    options.amend = true;
    let plan = session
        .prepare_commit(options.clone(), &displayed.head, &displayed.files)
        .unwrap();

    git(&repo, &["restore", "--staged", "--", "notes"]);
    assert_eq!(file, id(&session, "notes"));
    assert_eq!(
        session.commit_prepared(plan).unwrap_err().code,
        "stale_selection"
    );
    assert_eq!(
        session
            .prepare_commit(options, &displayed.head, &displayed.files)
            .unwrap_err()
            .code,
        "stale_selection"
    );
    assert_eq!(session.read_status().unwrap().head, displayed.head);
    assert_eq!(git(&repo, &["show", ":notes"]), "initial\n");
    assert_eq!(fs::read_to_string(repo.join("notes")).unwrap(), "private\n");
}

#[test]
fn prepared_commit_rejects_index_content_changes_even_on_an_unchecked_file() {
    let fixture = Fixture::new();
    let repo = fixture.repo("changed index", "main");
    commit_file(&repo, "notes", "initial\n", "root");
    fs::write(repo.join("notes"), "selected\n").unwrap();
    fs::write(repo.join("other"), "original\n").unwrap();
    git(&repo, &["add", "-A"]);
    let (session, _) = open("index", &repo);
    let displayed = session.read_status().unwrap();
    let select = commit(CommitSource::Selected(vec![id(&session, "notes")]));
    let index = commit(CommitSource::Index);
    let checked = session
        .prepare_commit(select, &displayed.head, &displayed.files)
        .unwrap();
    let staged = session
        .prepare_commit(index, &displayed.head, &displayed.files)
        .unwrap();
    fs::write(repo.join("other"), "updated\n").unwrap();
    git(&repo, &["add", "other"]);
    assert_eq!(session.read_status().unwrap().files, displayed.files);
    for plan in [checked, staged] {
        assert_eq!(
            session.commit_prepared(plan).unwrap_err().code,
            "stale_selection"
        );
    }
    assert_eq!(session.read_status().unwrap().head, displayed.head);
    assert_eq!(git(&repo, &["show", ":other"]), "updated\n");
}

#[test]
fn prepared_new_file_binds_contents_and_mode_until_confirmation() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let repo = fixture.repo("new file", "main");
    git(&repo, &["config", "core.filemode", "true"]);
    let file = repo.join("new");
    fs::write(&file, "initial\n").unwrap();
    let (session, _) = open("new", &repo);
    let displayed = session.read_status().unwrap();
    let options = commit(CommitSource::Selected(vec![id(&session, "new")]));
    let plan = session
        .prepare_commit(options, &displayed.head, &displayed.files)
        .unwrap();
    fs::write(&file, "different\n").unwrap();
    assert_eq!(
        session.commit_prepared(plan.clone()).unwrap_err().code,
        "stale_selection"
    );
    fs::write(&file, "initial\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        session.commit_prepared(plan.clone()).unwrap_err().code,
        "stale_selection"
    );
    assert!(git(&repo, &["ls-files"]).is_empty());
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    fs::write(repo.join("not selected"), "private\n").unwrap();
    session.commit_prepared(plan).unwrap();
    assert_eq!(git(&repo, &["ls-tree", "--name-only", "HEAD"]), "new\n");
    assert_eq!(git(&repo, &["show", "HEAD:new"]), "initial\n");
}

#[test]
fn prepared_commit_rejects_a_new_merge_even_when_both_trees_match() {
    let fixture = Fixture::new();
    let repo = fixture.repo("new merge", "main");
    commit_file(&repo, "notes", "initial\n", "root");
    git(&repo, &["switch", "-qc", "other"]);
    git(&repo, &["commit", "--allow-empty", "-qm", "other"]);
    git(&repo, &["switch", "-q", "main"]);
    let (session, _) = open("merge", &repo);
    let displayed = session.read_status().unwrap();
    let mut options = commit(CommitSource::Index);
    options.amend = true;
    let plan = session
        .prepare_commit(options, &displayed.head, &displayed.files)
        .unwrap();
    git(&repo, &["merge", "--no-ff", "--no-commit", "other"]);
    assert_eq!(
        session.commit_prepared(plan).unwrap_err().code,
        "stale_selection"
    );
    assert_eq!(session.read_status().unwrap().head, displayed.head);
    assert!(repo.join(".git/MERGE_HEAD").exists());
}

#[test]
fn prepared_partial_commit_rejects_empty_or_unavailable_layers() {
    use bushlark_core::FilePart;
    let fixture = Fixture::new();
    let repo = fixture.repo("partial preview", "main");
    commit_file(&repo, "notes", "initial\n", "root");
    fs::write(repo.join("notes"), "updated\n").unwrap();
    let (session, _) = open("preview", &repo);
    let displayed = session.read_status().unwrap();
    let diff = Arc::new(session.read_diff(&displayed.files[0].id).unwrap());
    let prepare = |staged, selections| {
        let part = FilePart {
            diff: diff.clone(),
            staged,
            selections,
        };
        let source = CommitSource::Partial {
            files: vec![],
            parts: vec![part],
        };
        session.prepare_commit(commit(source), &displayed.head, &displayed.files)
    };
    assert_eq!(
        prepare(true, vec![Hunk(0)]).unwrap_err().code,
        "stale_selection"
    );
    assert_eq!(prepare(false, vec![]).unwrap_err().code, "invalid_request");
    let plan = prepare(false, vec![Hunk(0)]).unwrap();
    fs::write(repo.join("notes"), "private\n").unwrap();
    assert_eq!(
        session.commit_prepared(plan).unwrap_err().code,
        "stale_selection"
    );
    assert_eq!(session.read_status().unwrap().head, displayed.head);
    assert_eq!(git(&repo, &["show", ":notes"]), "initial\n");
}

#[test]
fn editing_index_text_preserves_head_worktree_and_newer_edits() {
    let fixture = Fixture::new();
    let root = fixture.repo("index-editor", "main");
    commit_file(&root, "a[1].txt", "original\n", "first");
    fs::write(root.join("a[1].txt"), "staged\n").unwrap();
    git(&root, &["add", "a[1].txt"]);
    fs::write(root.join("a[1].txt"), "working\n").unwrap();
    let (session, _) = open("editor", &root);
    let file_id = id(&session, "a[1].txt");
    let preview = session.read_diff(&file_id).unwrap();
    assert_eq!(
        preview.text_layers().unwrap(),
        ["original\n", "staged\n", "working\n"]
    );
    session.save_index_text(&preview, "manual\n").unwrap();
    assert_eq!(git(&root, &["show", "HEAD:a[1].txt"]), "original\n");
    assert_eq!(git(&root, &["show", ":a[1].txt"]), "manual\n");
    assert_eq!(
        fs::read_to_string(root.join("a[1].txt")).unwrap(),
        "working\n"
    );
    assert_eq!(
        session
            .save_index_text(&preview, "stale\n")
            .unwrap_err()
            .code,
        "stale_selection"
    );
    let current = session.read_diff(&file_id).unwrap();
    fs::write(root.join("a[1].txt"), "newer work\n").unwrap();
    assert_eq!(
        session
            .save_index_text(&current, "outdated\n")
            .unwrap_err()
            .code,
        "stale_selection"
    );
    assert_eq!(git(&root, &["show", ":a[1].txt"]), "manual\n");
}
