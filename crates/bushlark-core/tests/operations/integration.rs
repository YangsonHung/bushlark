use super::*;
use bushlark_core::{
    ConflictChoice, ConflictKind, FileRewriteAction, IntegrationAction, MergeMode, OperationKind,
    OperationStep, ResetMode, TodoAction,
};

#[test]
fn a_new_rebase_base_must_still_contain_the_published_main_history() {
    let fixture = Fixture::new();
    let repo = fixture.repo("published-base", "main");
    commit_file(&repo, "version", "first", "first");
    git(&repo, &["branch", "base"]);
    commit_file(&repo, "version", "published", "published");
    git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let (session, _) = open("published-base", &repo);
    for has_local_commit in [false, true] {
        if has_local_commit {
            commit_file(&repo, "local", "private", "local");
        }
        let head = session.read_status().unwrap().head;
        let action = IntegrationAction::Rebase {
            target: "origin/main".to_owned(),
            options: bushlark_core::RebaseOptions {
                onto: Some("base".to_owned()),
                ..Default::default()
            },
        };
        assert_eq!(
            session.integrate(&head, action).unwrap_err().code,
            "action_unavailable"
        );
        assert_eq!(session.read_status().unwrap().head, head);
        assert_eq!(
            fs::read_to_string(repo.join("version")).unwrap(),
            "published"
        );
        assert!(git(&repo, &["status", "--porcelain"]).is_empty());
    }
}

#[test]
fn replaying_merges_uses_the_selected_parent_and_rebases_onto_a_distinct_base() {
    let fixture = Fixture::new();
    let repo = fixture.repo("merge-parents", "main");
    commit_file(&repo, "common", "base", "start");
    git(&repo, &["branch", "base"]);
    git(&repo, &["switch", "-c", "side"]);
    commit_file(&repo, "side", "theirs", "side");
    git(&repo, &["switch", "main"]);
    commit_file(&repo, "local", "ours", "local");
    git(&repo, &["merge", "-q", "--no-ff", "side", "-m", "both"]);
    git(&repo, &["commit", "-qm", "empty", "--allow-empty"]);
    let merge = git(&repo, &["rev-parse", "HEAD^"]).trim().to_owned();
    let (session, _) = open("merges", &repo);
    let parents = session.commit_parents(&merge).unwrap();
    assert_eq!(parents.len(), 2);
    git(&repo, &["switch", "-c", "pick", "base"]);
    for (index, path) in ["side", "local"].iter().enumerate() {
        let action = |revert| IntegrationAction::ReplayMerge {
            target: merge.clone(),
            mainline: parents[index].clone(),
            revert,
        };
        let head = session.read_status().unwrap().head;
        session.integrate(&head, action(false)).unwrap();
        assert!(repo.join(path).is_file());
        let head = session.read_status().unwrap().head;
        session.integrate(&head, action(true)).unwrap();
        assert!(!repo.join(path).exists());
    }
    git(&repo, &["switch", "-c", "new-base", "base"]);
    commit_file(&repo, "new", "basis", "new base");
    git(&repo, &["switch", "main"]);
    let head = session.read_status().unwrap().head;
    session
        .integrate(
            &head,
            IntegrationAction::Rebase {
                target: "base".into(),
                options: bushlark_core::RebaseOptions {
                    onto: Some("new-base".into()),
                    rebase_merges: true,
                    keep_empty: true,
                },
            },
        )
        .unwrap();
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "empty\n");
    assert_eq!(
        git(
            &repo,
            &["rev-list", "--count", "--merges", "new-base..HEAD"]
        ),
        "1\n"
    );
    for path in ["common", "local", "side", "new"] {
        assert!(repo.join(path).is_file());
    }
    assert_eq!(
        git(&repo, &["merge-base", "HEAD", "new-base"]),
        git(&repo, &["rev-parse", "new-base"])
    );
}

#[test]
fn file_rewrites_protect_raw_targets_and_canonically_equivalent_local_names() {
    let fixture = Fixture::new();
    let repo = fixture.repo("normalized", "topic");
    git(&repo, &["config", "core.precomposeUnicode", "false"]);
    commit_file(&repo, ".gitignore", "*.txt\n.env\n", "ignore");
    let tracked = "café.txt";
    let alias = "cafe\u{301}.txt";
    fs::write(repo.join(tracked), "committed").unwrap();
    fs::write(repo.join(".env"), "original").unwrap();
    git(&repo, &["add", "--force", "--", tracked, ".env"]);
    commit_file(&repo, "other", "base", "both");
    let (session, summary) = open("normalized", &repo);
    let oid = summary.head.oid().unwrap();
    let plan = session.prepare_file_rewrite(&summary.head, oid).unwrap();
    let selected = plan.paths().map(|p| p != "other").collect::<Vec<_>>();
    let result = session
        .rewrite_commit_files(&plan, &selected, FileRewriteAction::Remove, false)
        .unwrap();
    fs::write(repo.join(alias), "nfd private").unwrap();
    assert_eq!(
        session.undo_file_rewrite(&result).unwrap_err().code,
        "action_unavailable"
    );
    assert_eq!(fs::read_to_string(repo.join(alias)).unwrap(), "nfd private");
    fs::remove_file(repo.join(alias)).unwrap();
    git(&repo, &["replace", oid, "HEAD"]);
    fs::write(repo.join(".env"), "private").unwrap();
    assert_eq!(
        session.undo_file_rewrite(&result).unwrap_err().code,
        "action_unavailable"
    );
    assert_eq!(fs::read_to_string(repo.join(".env")).unwrap(), "private");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]).trim(), result.new_head());
    fs::remove_file(repo.join(".env")).unwrap();
    git(&repo, &["replace", "-d", oid]);
    session.undo_file_rewrite(&result).unwrap();
    git(&repo, &["rm", tracked]);
    commit_file(&repo, "other", "next", "delete one");
    fs::write(repo.join(alias), "local").unwrap();
    let head = session.read_status().unwrap().head;
    let plan = session
        .prepare_file_rewrite(&head, head.oid().unwrap())
        .unwrap();
    let selected = plan
        .paths()
        .map(|p| p.ends_with(".txt"))
        .collect::<Vec<_>>();
    assert_eq!(
        session
            .rewrite_commit_files(&plan, &selected, FileRewriteAction::Remove, false)
            .unwrap_err()
            .code,
        "action_unavailable"
    );
    assert_eq!(fs::read_to_string(repo.join(alias)).unwrap(), "local");
    assert_eq!(session.read_status().unwrap().head, head);
}

#[test]
fn removing_files_replays_later_commits_and_preserves_the_abort_target() {
    for conflict in [false, true] {
        let fixture = Fixture::new();
        let repo = fixture.repo("remove-files", "topic");
        fs::write(repo.join("drop"), "drop me\n").unwrap();
        fs::write(repo.join("keep"), "keep me\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "original"]);
        let root = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        let next = if conflict { "drop" } else { "extra" };
        commit_file(&repo, next, "successor\n", "later");
        let before = git(&repo, &["rev-parse", "HEAD"]);
        let (session, summary) = open("remove-files", &repo);
        let plan = session.prepare_file_rewrite(&summary.head, &root).unwrap();
        let selected = plan.paths().map(|p| p == "drop").collect::<Vec<_>>();
        let remove =
            || session.rewrite_commit_files(&plan, &selected, FileRewriteAction::Remove, false);
        fs::write(repo.join("keep"), "private\n").unwrap();
        assert!(remove().is_err());
        assert_eq!(fs::read_to_string(repo.join("keep")).unwrap(), "private\n");
        assert_eq!(git(&repo, &["rev-parse", "HEAD"]), before);
        git(&repo, &["restore", "keep"]);
        let result = remove();
        if conflict {
            assert!(result.is_err());
            let op = session.read_operation().unwrap().unwrap();
            assert!(op.conflicted);
            session.resume_operation(&op, OperationStep::Abort).unwrap();
        } else {
            let edit = result.unwrap();
            assert!(!repo.join("drop").exists());
            assert_eq!(git(&repo, &["log", "--format=%s"]), "later\noriginal\n");
            assert_eq!(git(&repo, &["show", "HEAD:extra"]), "successor\n");
            fs::write(repo.join("drop"), "private\n").unwrap();
            assert!(session.undo_file_rewrite(&edit).is_err());
            assert_eq!(fs::read_to_string(repo.join("drop")).unwrap(), "private\n");
            fs::remove_file(repo.join("drop")).unwrap();
            session.undo_file_rewrite(&edit).unwrap();
        }
        assert_eq!(git(&repo, &["rev-parse", "HEAD"]), before);
        assert_eq!(fs::read_to_string(repo.join(next)).unwrap(), "successor\n");
        assert!(git(&repo, &["status", "--porcelain"]).is_empty());
    }
}

#[test]
fn commit_split_rejects_replaced_parents_and_undo_protects_both_new_commits() {
    let fixture = Fixture::new();
    let repo = fixture.repo("replace-history", "main");
    commit_file(&repo, "a", "base", "parent");
    let original = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    git(&repo, &["switch", "-c", "local-only"]);
    commit_file(&repo, "a", "private content", "local");
    git(&repo, &["switch", "main"]);
    fs::write(repo.join("a"), "changed").unwrap();
    commit_file(&repo, "b", "kept", "kept");
    git(&repo, &["commit", "-qam", "composite", "--amend"]);
    let before = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    let (session, summary) = open("replace-history", &repo);
    git(&repo, &["replace", &original, "local-only"]);
    let plan = session
        .prepare_file_rewrite(&summary.head, &before)
        .unwrap();
    assert!(
        session
            .rewrite_commit_files(
                &plan,
                &[true, false],
                FileRewriteAction::Extract("split"),
                false
            )
            .is_err()
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]).trim(), before);
    git(&repo, &["replace", "-d", &original]);
    let plan = session
        .prepare_file_rewrite(&summary.head, &before)
        .unwrap();
    let split = session
        .rewrite_commit_files(
            &plan,
            &[true, false],
            FileRewriteAction::Extract("split"),
            false,
        )
        .unwrap();
    assert_eq!(git(&repo, &["show", "HEAD^:a"]), "base");
    git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD^"]);
    assert_eq!(
        session.undo_file_rewrite(&split).unwrap_err().code,
        "action_unavailable"
    );
    assert_eq!(
        git(&repo, &["rev-parse", "HEAD"]).trim(),
        split.extracted_oid().unwrap()
    );
}

#[test]
fn splitting_commit_files_keeps_dirty_layers_and_can_only_undo_at_the_same_tip() {
    let fixture = Fixture::new();
    let repo = fixture.repo("extract", "topic");
    let weird = "line\nname*";
    fs::write(repo.join(weird), "extracted\n").unwrap();
    fs::write(repo.join("kept"), "original\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(
        &repo,
        &[
            "commit",
            "-qm",
            "both files",
            "--author",
            "Old Author <author@example.invalid>",
        ],
    );
    let source = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    commit_file(&repo, "kept", "later\n", "later change");
    fs::write(repo.join(weird), "staged\n").unwrap();
    git(&repo, &["add", "--", weird]);
    fs::write(repo.join(weird), "working\n").unwrap();
    fs::write(repo.join("private"), "untracked").unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let layers = || {
        (
            git(&repo, &["rev-parse", "HEAD^{tree}"]),
            git(&repo, &["ls-files", "--stage", "-z"]),
            fs::read(repo.join(weird)).unwrap(),
            fs::read(repo.join("private")).unwrap(),
        )
    };
    let expected = layers();
    let (session, summary) = open("extract", &repo);
    let plan = session
        .prepare_file_rewrite(&summary.head, &source)
        .unwrap();
    let selected = plan.paths().map(|name| name == weird).collect::<Vec<_>>();
    git(&repo, &["config", "commit.gpgSign", "true"]);
    git(&repo, &["config", "gpg.program", "/usr/bin/false"]);
    assert!(
        session
            .rewrite_commit_files(
                &plan,
                &selected,
                FileRewriteAction::Extract("signing required"),
                false
            )
            .is_err()
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(layers(), expected);
    git(&repo, &["config", "commit.gpgSign", "false"]);
    assert!(
        session
            .rewrite_commit_files(
                &plan,
                &[true, true],
                FileRewriteAction::Extract("everything"),
                false
            )
            .is_err()
    );
    let extraction = session
        .rewrite_commit_files(
            &plan,
            &selected,
            FileRewriteAction::Extract("#312 selected only"),
            false,
        )
        .unwrap();
    assert_eq!(layers(), expected);
    assert_eq!(
        git(&repo, &["log", "--format=%s"]),
        "later change\n#312 selected only\nboth files\n"
    );
    assert_eq!(
        git(&repo, &["show", "-s", "--format=%an", "HEAD^"]),
        "Old Author\n"
    );
    assert_eq!(
        git(&repo, &["ls-tree", "-r", "--name-only", "HEAD~2"]),
        "kept\n"
    );
    assert_eq!(
        git(&repo, &["rev-parse", "HEAD^"]).trim(),
        extraction.extracted_oid().unwrap()
    );
    session.undo_file_rewrite(&extraction).unwrap();
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(layers(), expected);
    let second = session
        .rewrite_commit_files(&plan, &selected, FileRewriteAction::Extract("part"), false)
        .unwrap();
    git(&repo, &["commit", "--allow-empty", "-qm", "new head"]);
    assert_eq!(
        session.undo_file_rewrite(&second).unwrap_err().code,
        "stale_selection"
    );
    assert_eq!(
        session
            .rewrite_commit_files(&plan, &selected, FileRewriteAction::Extract("again"), false)
            .unwrap_err()
            .code,
        "stale_selection"
    );
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "new head\n");
}

#[test]
fn replay_path_checks_include_roots_even_if_the_log_hides_them() {
    let fixture = Fixture::new();
    let repo = fixture.repo("hidden-root", "main");
    commit_file(&repo, "local", "tracked", "unrelated root");
    git(&repo, &["switch", "--orphan", "independent"]);
    commit_file(&repo, ".gitignore", "local\n", "ignore");
    git(&repo, &["config", "log.showRoot", "false"]);
    fs::write(repo.join("local"), "private").unwrap();
    let (session, summary) = open("independent", &repo);
    let error = session
        .integrate(&summary.head, IntegrationAction::CherryPick("main".into()))
        .unwrap_err();
    assert_eq!(error.code, "action_unavailable");
    assert_eq!(fs::read_to_string(repo.join("local")).unwrap(), "private");
    assert_eq!(session.read_status().unwrap().head, summary.head);
}

#[test]
fn continuing_an_external_rebase_checks_pending_reset_labels_for_local_files() {
    let fixture = Fixture::new();
    let repo = fixture.repo("paused-reset", "main");
    commit_file(&repo, ".gitignore", "local\n", "ignore local");
    fs::write(repo.join("local"), "committed").unwrap();
    git(&repo, &["add", "-f", "local"]);
    git(&repo, &["commit", "-qm", "add local"]);
    git(&repo, &["rm", "local"]);
    git(&repo, &["commit", "-qm", "remove local"]);
    let editor = fixture.0.join("sequence.sh");
    fs::write(&editor, r#"printf 'label onto\npick %s\nbreak\nreset onto\n' "$(/usr/bin/git rev-parse main)" > "$1""#).unwrap();
    let rebase = git_command(&repo)
        .args(["rebase", "-i", "HEAD^"])
        .env(
            "GIT_SEQUENCE_EDITOR",
            format!("/bin/sh '{}'", editor.display()),
        )
        .output()
        .unwrap();
    assert_git_success(&["rebase", "-i", "HEAD^"], &rebase);
    let (session, _) = open("paused-reset", &repo);
    let operation = session.read_operation().unwrap().unwrap();
    fs::write(repo.join("local"), "private").unwrap();
    let error = session
        .resume_operation(&operation, OperationStep::Continue)
        .unwrap_err();
    assert_eq!(error.code, "action_unavailable");
    assert_eq!(fs::read_to_string(repo.join("local")).unwrap(), "private");
    fs::remove_file(repo.join("local")).unwrap();
    session
        .resume_operation(&operation, OperationStep::Continue)
        .unwrap();
    assert_eq!(fs::read_to_string(repo.join("local")).unwrap(), "committed");
}

#[test]
fn checkout_like_operations_preserve_new_ignored_files_before_and_after_a_conflict() {
    let fixture = Fixture::new();
    let repo = fixture.repo("ignored-recovery", "main");
    commit_file(&repo, ".gitignore", "local\n", "ignore local file");
    commit_file(&repo, "tracked", "base\n", "base");
    git(&repo, &["switch", "-c", "feature"]);
    commit_file(&repo, "tracked", "feature\n", "conflict");
    fs::write(repo.join("local"), "versioned").unwrap();
    git(&repo, &["add", "-f", "local"]);
    git(&repo, &["commit", "-qm", "tracked later"]);
    git(&repo, &["switch", "-c", "remove"]);
    git(&repo, &["rm", "local"]);
    git(&repo, &["commit", "-qm", "remove"]);
    git(&repo, &["switch", "main"]);
    commit_file(&repo, "tracked", "main\n", "upstream");
    let (session, summary) = open("main", &repo);
    let index = git(&repo, &["write-tree"]);
    let local = repo.join("local");
    fs::write(&local, "private").unwrap();
    for mode in [ResetMode::Hard, ResetMode::Keep] {
        let plan = session
            .prepare_reset(&summary.head, "feature", mode)
            .unwrap();
        assert_eq!(session.reset(&plan).unwrap_err().code, "action_unavailable");
    }
    for action in [
        IntegrationAction::CherryPick("feature".into()),
        IntegrationAction::Revert("remove".into()),
    ] {
        assert_eq!(
            session.integrate(&summary.head, action).unwrap_err().code,
            "action_unavailable"
        );
    }
    assert_eq!(session.read_status().unwrap().head, summary.head);
    assert_eq!(git(&repo, &["write-tree"]), index);
    assert_eq!(fs::read_to_string(&local).unwrap(), "private");
    fs::remove_file(&local).unwrap();
    git(&repo, &["switch", "feature"]);
    let feature = session.read_status().unwrap().head;
    assert!(
        session
            .integrate(
                &feature,
                IntegrationAction::Rebase {
                    options: Default::default(),
                    target: "main".into()
                }
            )
            .is_err()
    );
    let file = session
        .read_status()
        .unwrap()
        .files
        .into_iter()
        .find(|file| file.unmerged)
        .unwrap();
    session
        .resolve_conflict(
            &session.read_conflict(&file.id).unwrap(),
            ConflictChoice::Theirs,
        )
        .unwrap();
    let plan = session.read_operation().unwrap().unwrap();
    fs::write(&local, "private again").unwrap();
    let before = git(&repo, &["ls-files", "--stage"]);
    for step in [
        OperationStep::Abort,
        OperationStep::Continue,
        OperationStep::Skip,
    ] {
        assert_eq!(
            session.resume_operation(&plan, step).unwrap_err().code,
            "action_unavailable"
        );
        assert_eq!(fs::read_to_string(&local).unwrap(), "private again");
        assert_eq!(git(&repo, &["ls-files", "--stage"]), before);
        assert_eq!(session.read_operation().unwrap().unwrap(), plan);
    }
    fs::remove_file(&local).unwrap();
    session
        .resume_operation(&plan, OperationStep::Continue)
        .unwrap();
    assert_eq!(fs::read_to_string(&local).unwrap(), "versioned");
}

#[test]
fn symbolic_link_conflict_uses_target_bytes_and_never_edits_the_destination() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    let repo = fixture.repo("links", "main");
    fs::write(fixture.0.join("mine"), "private").unwrap();
    fs::write(fixture.0.join("other"), "untouched").unwrap();
    let link = repo.join("alias");
    let change = |target: &str| {
        if link.is_symlink() {
            fs::remove_file(&link).unwrap();
        }
        symlink(target, &link).unwrap();
        git(&repo, &["add", "alias"]);
        git(&repo, &["commit", "-qm", target]);
    };
    change("../base");
    git(&repo, &["switch", "-c", "other"]);
    change("../other");
    git(&repo, &["switch", "main"]);
    change("../mine");
    let (session, summary) = open("links", &repo);
    assert!(
        session
            .integrate(
                &summary.head,
                IntegrationAction::Merge {
                    target: "other".into(),
                    mode: MergeMode::Default,
                }
            )
            .is_err()
    );
    let id = &session.read_status().unwrap().files[0].id;
    let conflict = session.read_conflict(id).unwrap();
    assert_eq!(conflict.kind, ConflictKind::SymbolicLink);
    assert_eq!(conflict.working.as_deref(), Some(&b"../mine"[..]));
    assert!(
        session
            .resolve_conflict(&conflict, ConflictChoice::Edited("never".into()))
            .is_err()
    );
    session
        .resolve_conflict(&conflict, ConflictChoice::Theirs)
        .unwrap();
    assert_eq!(fs::read_link(&link).unwrap(), Path::new("../other"));
    assert_eq!(git(&repo, &["show", ":alias"]), "../other");
    assert_eq!(
        fs::read_to_string(fixture.0.join("mine")).unwrap(),
        "private"
    );
    assert_eq!(
        fs::read_to_string(fixture.0.join("other")).unwrap(),
        "untouched"
    );
}

#[test]
fn gitlink_conflict_updates_only_the_parent_index() {
    let fixture = Fixture::new();
    let repo = fixture.repo("parent", "main");
    let nested = fixture.repo("nested", "main");
    let version = |name: &str| {
        commit_file(&nested, "source", name, name);
        let oid = git(&nested, &["rev-parse", "HEAD"]).trim().to_string();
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
    version("base");
    git(&repo, &["switch", "-c", "other"]);
    let other = version("theirs");
    git(&repo, &["switch", "main"]);
    let mine = version("ours");
    let (session, summary) = open("parent", &repo);
    assert!(
        session
            .integrate(
                &summary.head,
                IntegrationAction::Merge {
                    target: "other".into(),
                    mode: MergeMode::Default,
                }
            )
            .is_err()
    );
    fs::create_dir_all(repo.join("module")).unwrap();
    fs::write(repo.join("module/private"), "local edits").unwrap();
    let file = session
        .read_status()
        .unwrap()
        .files
        .into_iter()
        .find(|entry| entry.unmerged)
        .unwrap();
    let conflict = session.read_conflict(&file.id).unwrap();
    assert_eq!(conflict.kind, ConflictKind::Submodule);
    assert_eq!(conflict.ours.as_deref(), Some(mine.as_bytes()));
    session
        .resolve_conflict(&conflict, ConflictChoice::Theirs)
        .unwrap();
    assert_eq!(git(&repo, &["rev-parse", ":module"]).trim(), other);
    assert!(git(&repo, &["ls-files", "-u"]).is_empty());
    assert_eq!(
        fs::read_to_string(repo.join("module/private")).unwrap(),
        "local edits"
    );
}

#[test]
fn interactive_rebase_checks_original_range_and_resumes_reword_after_edit() {
    let fixture = Fixture::new();
    let repo = fixture.repo("topic 'quoted' $name", "topic");
    for name in ["first", "second", "third", "fourth", "fifth", "last"] {
        commit_file(&repo, name, name, name);
    }
    let (session, _) = open("topic", &repo);
    let first = git(&repo, &["rev-list", "--max-parents=0", "HEAD"]);
    let mut plan = session.read_rebase_plan(first.trim()).unwrap();
    let mut duplicated = plan.clone();
    duplicated.entries[1] = plan.entries[0].clone();
    assert_eq!(
        session.interactive_rebase(&duplicated).unwrap_err().code,
        "stale_selection"
    );
    plan.entries.swap(0, 1);
    plan.entries[0].action = TodoAction::Edit;
    plan.entries[1].action = TodoAction::Reword;
    plan.entries[1].message = "renamed $(touch injected)\n\n.\nexec false\n:payload".into();
    plan.entries[1]
        .message
        .push_str("\n#123 omitted\n#Bushlark# actual content");
    plan.entries[2].action = TodoAction::Fixup;
    plan.entries[3].action = TodoAction::Squash;
    plan.entries[4].action = TodoAction::Drop;
    session.interactive_rebase(&plan).unwrap();
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "second\n");
    session.close();
    let (reopened, _) = open("reopened", &repo);
    let operation = reopened.read_operation().unwrap().unwrap();
    assert_eq!(operation.kind, OperationKind::Rebase);
    reopened
        .resume_operation(&operation, OperationStep::Continue)
        .unwrap();
    assert!(reopened.read_operation().unwrap().is_none());
    assert_eq!(
        git(&repo, &["log", "--reverse", "--format=%s"]),
        "second\nrenamed $(touch injected)\nlast\n"
    );
    let combined = git(&repo, &["log", "-1", "--format=%B", "HEAD^"]);
    assert!(combined.contains(".\nexec false\n:payload"), "{combined}");
    assert!(
        combined.contains("#123 omitted\n#Bushlark# actual content"),
        "{combined}"
    );
    assert!(combined.contains("fourth"));
    assert!(!combined.contains("#Bushlark##"), "{combined}");
    assert!(!combined.contains("third"));
    assert!(!repo.join("injected").exists());
    assert!(!repo.join("fifth").exists());
    assert_eq!(
        reopened.interactive_rebase(&plan).unwrap_err().code,
        "stale_selection"
    );
}

#[test]
fn merge_resolution_is_literal_and_rejects_stale_working_bytes() {
    let fixture = Fixture::new();
    let repo = fixture.repo("merge", "main");
    let filename = "a*\n.txt";
    commit_file(&repo, filename, "base\n", "base");
    git(&repo, &["switch", "-qc", "other"]);
    commit_file(&repo, filename, "other\n", "other");
    git(&repo, &["switch", "-q", "main"]);
    commit_file(&repo, filename, "main\n", "main");
    let (session, summary) = open("main", &repo);
    let merge = IntegrationAction::Merge {
        target: "other".into(),
        mode: MergeMode::Default,
    };
    assert!(session.integrate(&summary.head, merge).is_err());
    let operation = session.read_operation().unwrap().unwrap();
    assert_eq!(operation.kind, OperationKind::Merge);
    assert!(operation.conflicted);
    let id = &session.read_status().unwrap().files[0].id;
    let file = session.read_conflict(id).unwrap();
    assert_eq!(file.base.as_deref(), Some(&b"base\n"[..]));
    assert_eq!(file.ours.as_deref(), Some(&b"main\n"[..]));
    assert_eq!(file.theirs.as_deref(), Some(&b"other\n"[..]));
    fs::write(repo.join(filename), "external edit\n").unwrap();
    assert_eq!(
        session
            .resolve_conflict(&file, ConflictChoice::Ours)
            .unwrap_err()
            .code,
        "stale_selection"
    );
    let file = session.read_conflict(id).unwrap();
    fs::write(repo.join("ab\n.txt"), "keep\n").unwrap();
    session
        .resolve_conflict(&file, ConflictChoice::Edited("resolved\n".into()))
        .unwrap();
    assert_eq!(
        session
            .resume_operation(&operation, OperationStep::Continue)
            .unwrap_err()
            .code,
        "stale_selection"
    );
    let resolved = session.read_operation().unwrap().unwrap();
    session
        .resume_operation(&resolved, OperationStep::Continue)
        .unwrap();
    assert_eq!(
        git(&repo, &["show", &format!("HEAD:{filename}")]),
        "resolved\n"
    );
    assert_eq!(git(&repo, &["ls-files", "--", "ab\n.txt"]), "");
    assert!(session.read_operation().unwrap().is_none());
}

#[test]
fn linked_rebase_uses_the_selected_side_and_can_abort_or_skip() {
    let fixture = Fixture::new();
    let (upstream, topic, original) = prepare_linked_rebase(&fixture);
    let (session, _) = open("linked", &topic);
    assert!(
        open("upstream", &upstream)
            .0
            .read_operation()
            .unwrap()
            .is_none()
    );
    let operation = session.read_operation().unwrap().unwrap();
    session
        .resume_operation(&operation, OperationStep::Abort)
        .unwrap();
    assert_eq!(git(&topic, &["rev-parse", "HEAD"]), original);
    let action = IntegrationAction::Rebase {
        options: Default::default(),
        target: "upstream".into(),
    };
    let head = session.read_status().unwrap().head;
    assert!(session.integrate(&head, action.clone()).is_err());
    let id = &session.read_status().unwrap().files[0].id;
    let file = session.read_conflict(id).unwrap();
    session
        .resolve_conflict(&file, ConflictChoice::Theirs)
        .unwrap();
    assert_eq!(git(&topic, &["show", ":conflict.txt"]), "topic\n");
    let operation = session.read_operation().unwrap().unwrap();
    session
        .resume_operation(&operation, OperationStep::Abort)
        .unwrap();
    assert!(session.integrate(&head, action).is_err());
    let operation = session.read_operation().unwrap().unwrap();
    session
        .resume_operation(&operation, OperationStep::Skip)
        .unwrap();
    assert_eq!(git(&topic, &["show", "HEAD:conflict.txt"]), "upstream\n");
    assert_eq!(git(&topic, &["show", "HEAD:later.txt"]), "later\n");
}

#[test]
fn cherry_pick_deletion_and_revert_recover_with_the_correct_operation() {
    let fixture = Fixture::new();
    let repo = fixture.repo("deletion", "main");
    commit_file(&repo, "file", "base", "base");
    git(&repo, &["switch", "-qc", "delete"]);
    git(&repo, &["rm", "--", "file"]);
    let body = "remove\n\n# Conflicts:\nReal release details";
    git(&repo, &["commit", "-qm", body]);
    git(&repo, &["config", "core.commentChar", ";"]);
    git(&repo, &["switch", "-q", "main"]);
    commit_file(&repo, "file", "local", "local");
    let (session, summary) = open("main", &repo);
    assert!(
        session
            .integrate(
                &summary.head,
                IntegrationAction::CherryPick("delete".into())
            )
            .is_err()
    );
    let id = &session.read_status().unwrap().files[0].id;
    let file = session.read_conflict(id).unwrap();
    assert!(file.theirs.is_none());
    session
        .resolve_conflict(&file, ConflictChoice::Theirs)
        .unwrap();
    let operation = session.read_operation().unwrap().unwrap();
    assert_eq!(operation.kind, OperationKind::CherryPick);
    assert_eq!(operation.message.as_deref(), Some(body));
    session
        .resume_operation(&operation, OperationStep::Continue)
        .unwrap();
    assert!(!repo.join("file").exists());

    let removed = git(&repo, &["rev-parse", "HEAD"]);
    commit_file(&repo, "file", "replacement", "replacement");
    let head = session.read_status().unwrap().head;
    assert!(
        session
            .integrate(&head, IntegrationAction::Revert(removed.trim().into()))
            .is_err()
    );
    let operation = session.read_operation().unwrap().unwrap();
    assert_eq!(operation.kind, OperationKind::Revert);
    session
        .resume_operation(&operation, OperationStep::Abort)
        .unwrap();
    assert_eq!(session.read_status().unwrap().head, head);
    assert_eq!(
        fs::read_to_string(repo.join("file")).unwrap(),
        "replacement"
    );
}

#[test]
fn reset_modes_distinguish_head_index_and_worktree_and_reject_a_stale_head() {
    let fixture = Fixture::new();
    let repo = fixture.repo("reset", "main");
    commit_file(&repo, "file", "base", "base");
    let base = git(&repo, &["rev-parse", "HEAD"]);
    commit_file(&repo, "file", "later", "later");
    fs::write(repo.join("file"), "dirty").unwrap();
    let (session, summary) = open("main", &repo);
    let prepare = |head: &HeadState, mode| session.prepare_reset(head, base.trim(), mode).unwrap();
    let hard = prepare(&summary.head, ResetMode::Hard);
    assert!(
        session
            .reset(&prepare(&summary.head, ResetMode::Keep))
            .is_err()
    );
    assert_eq!(git(&repo, &["show", "HEAD:file"]), "later");
    session
        .reset(&prepare(&summary.head, ResetMode::Soft))
        .unwrap();
    assert_eq!(git(&repo, &["show", "HEAD:file"]), "base");
    assert_eq!(git(&repo, &["show", ":file"]), "later");
    assert_eq!(session.reset(&hard).unwrap_err().code, "stale_selection");
    let head = session.read_status().unwrap().head;
    let mixed = prepare(&head, ResetMode::Mixed);
    git(&repo, &["add", "file"]);
    assert_eq!(session.reset(&mixed).unwrap_err().code, "stale_selection");
    assert_eq!(git(&repo, &["show", ":file"]), "dirty");
    session.reset(&prepare(&head, ResetMode::Mixed)).unwrap();
    assert_eq!(git(&repo, &["show", ":file"]), "base");
    assert_eq!(fs::read_to_string(repo.join("file")).unwrap(), "dirty");
    let hard = prepare(&head, ResetMode::Hard);
    fs::write(repo.join("file"), "other").unwrap();
    assert_eq!(session.reset(&hard).unwrap_err().code, "stale_selection");
    assert_eq!(fs::read_to_string(repo.join("file")).unwrap(), "other");
    session.reset(&prepare(&head, ResetMode::Hard)).unwrap();
    assert_eq!(fs::read_to_string(repo.join("file")).unwrap(), "base");
}

#[test]
fn reword_survives_a_conflict_in_the_reworded_commit() {
    let fixture = Fixture::new();
    let repo = fixture.repo("interrupted", "topic");
    commit_file(&repo, "notes", "base\n", "base");
    commit_file(&repo, "notes", "one\n", "one");
    let first = git(&repo, &["rev-parse", "HEAD"]);
    commit_file(&repo, "notes", "two\n", "two");
    let (session, _) = open("topic", &repo);
    let mut plan = session.read_rebase_plan(first.trim()).unwrap();
    plan.entries[0].action = TodoAction::Drop;
    plan.entries[1].action = TodoAction::Reword;
    plan.entries[1].message = "#123 task".into();
    assert!(session.interactive_rebase(&plan).is_err());
    session.close();

    let (reopened, _) = open("reopened", &repo);
    let id = &reopened.read_status().unwrap().files[0].id;
    let file = reopened.read_conflict(id).unwrap();
    reopened
        .resolve_conflict(&file, ConflictChoice::Theirs)
        .unwrap();
    let operation = reopened.read_operation().unwrap().unwrap();
    reopened
        .resume_operation(&operation, OperationStep::Continue)
        .unwrap();
    assert_eq!(git(&repo, &["log", "--format=%s"]), "#123 task\nbase\n");
    assert_eq!(git(&repo, &["show", "HEAD:notes"]), "two\n");
}

#[test]
fn rebase_confirmation_rejects_changes_to_tracked_files_index_or_todo() {
    let fixture = Fixture::new();
    let repo = fixture.repo("approval", "topic");
    commit_file(&repo, "unrelated", "before", "unrelated");
    commit_file(&repo, "notes", "base", "base");
    commit_file(&repo, "notes", "one", "one");
    let first = git(&repo, &["rev-parse", "HEAD"]);
    commit_file(&repo, "notes", "two", "two");
    commit_file(&repo, "later", "later", "later");
    let (session, _) = open("topic", &repo);
    let mut plan = session.read_rebase_plan(first.trim()).unwrap();
    plan.entries[0].action = TodoAction::Drop;
    assert!(session.interactive_rebase(&plan).is_err());
    let operation = session.read_operation().unwrap().unwrap();
    fs::write(repo.join("unrelated"), "changed").unwrap();
    for action in [OperationStep::Abort, OperationStep::Skip] {
        assert_eq!(
            session
                .resume_operation(&operation, action)
                .unwrap_err()
                .code,
            "stale_selection"
        );
    }
    assert_eq!(
        fs::read_to_string(repo.join("unrelated")).unwrap(),
        "changed"
    );
    let operation = session.read_operation().unwrap().unwrap();
    fs::write(repo.join("unrelated"), "updated").unwrap();
    assert_eq!(
        session
            .resume_operation(&operation, OperationStep::Abort)
            .unwrap_err()
            .code,
        "stale_selection"
    );
    git(&repo, &["add", "notes"]);
    let operation = session.read_operation().unwrap().unwrap();
    fs::write(repo.join("new"), "new").unwrap();
    git(&repo, &["add", "new"]);
    assert_eq!(
        session
            .resume_operation(&operation, OperationStep::Continue)
            .unwrap_err()
            .code,
        "stale_selection"
    );
    let operation = session.read_operation().unwrap().unwrap();
    let todo = repo.join(".git/rebase-merge/git-rebase-todo");
    let contents = fs::read_to_string(&todo).unwrap();
    assert!(contents.contains("pick "));
    fs::write(todo, contents.replace("pick ", "drop ")).unwrap();
    assert_eq!(
        session
            .resume_operation(&operation, OperationStep::Continue)
            .unwrap_err()
            .code,
        "stale_selection"
    );
    assert_eq!(git(&repo, &["show", ":new"]), "new");
}

#[test]
fn worktree_removal_preserves_a_clean_rebase_paused_at_edit() {
    let fixture = Fixture::new();
    let root = fixture.repo("root", "main");
    commit_file(&root, "file", "one", "base");
    let work = fixture.0.join("linked");
    git(
        &root,
        &["worktree", "add", "-b", "topic", work.to_str().unwrap()],
    );
    commit_file(&work, "file", "two", "edit this");
    let first = git(&work, &["rev-parse", "HEAD"]);
    commit_file(&work, "file", "three", "pending");
    let (topic, _) = open("topic", &work);
    let mut plan = topic.read_rebase_plan(first.trim()).unwrap();
    plan.entries[0].action = TodoAction::Edit;
    topic.interactive_rebase(&plan).unwrap();
    let operation = topic.read_operation().unwrap().unwrap();
    assert!(topic.read_status().unwrap().files.is_empty());
    let (main, _) = open("main", &root);
    let expected = main.read_repository_info().unwrap().worktrees.remove(1);
    let remove = bushlark_core::RepositoryOperation::RemoveWorktree { expected };
    assert_eq!(
        main.perform_operation(remove).unwrap_err().code,
        "action_unavailable"
    );
    topic
        .resume_operation(&operation, OperationStep::Continue)
        .unwrap();
    assert_eq!(git(&work, &["show", "HEAD:file"]), "three");
}
