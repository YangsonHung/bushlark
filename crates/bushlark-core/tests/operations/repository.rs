use super::{Fixture, commit_file, fs, git, open};
use bushlark_core::{HeadState, PullMode, RepositoryOperation::*};

#[test]
fn editing_repository_identity_preserves_other_config_and_rejects_stale_settings() {
    use bushlark_core::GitIdentity;
    let fixture = Fixture::new();
    let repo = fixture.repo("identity", "main");
    git(&repo, &["config", "example.preserve", "unrelated"]);
    let (session, _) = open("identity", &repo);
    let before = session.repository_identity().unwrap();
    assert_eq!(before.sign_commits, Some(false));
    let next = GitIdentity {
        name: "Editor".into(),
        email: "editor@example.invalid".into(),
        signing_key: "/example/key.pub".into(),
        signing_format: "ssh".into(),
        sign_commits: Some(true),
    };
    git(&repo, &["config", "user.name", "Changed outside"]);
    assert_eq!(
        session
            .save_repository_identity(&before, &next)
            .unwrap_err()
            .code,
        "stale_selection"
    );
    let current = session.repository_identity().unwrap();
    assert_eq!(current.name, "Changed outside");
    session.save_repository_identity(&current, &next).unwrap();
    assert_eq!(session.repository_identity().unwrap(), next);
    session
        .save_repository_identity(&next, &GitIdentity::default())
        .unwrap();
    assert_eq!(
        session.repository_identity().unwrap(),
        GitIdentity::default()
    );
    assert_eq!(
        git(&repo, &["config", "--local", "example.preserve"]),
        "unrelated\n"
    );
    assert_eq!(
        git(&repo, &["config", "--local", "core.hooksPath"]),
        "/dev/null\n"
    );
}

#[test]
fn deleting_a_remote_branch_follows_fetch_rules_and_rejects_ambiguity() {
    use bushlark_core::RemoteRefAction;
    let fixture = Fixture::new();
    let repo = fixture.repo("mapping", "main");
    commit_file(&repo, "file", "first", "base");
    let remote = fixture.0.join("upstream.git");
    git(
        &fixture.0,
        &["init", "--bare", "--template=", "upstream.git"],
    );
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(
        &repo,
        &[
            "config",
            "remote.origin.fetch",
            "+refs/heads/release/*:refs/remotes/origin/*",
        ],
    );
    git(
        &repo,
        &[
            "push",
            "origin",
            "HEAD:refs/heads/build",
            "HEAD:refs/heads/release/build",
        ],
    );
    git(&repo, &["fetch", "origin"]);
    let (session, _) = open("mapping", &repo);
    let selected = session
        .read_history_refs()
        .unwrap()
        .refs
        .into_iter()
        .find(|item| item.name == "origin/build")
        .unwrap();
    let plan = || session.plan_remote_ref("origin", &selected, RemoteRefAction::Delete);
    let remove = plan().unwrap();
    assert!(remove.description().contains("refs/heads/release/build"));
    let preview = session
        .read_push_preview("origin", "main", Some("release/build"))
        .unwrap();
    assert!(preview.commits.is_empty());
    git(
        &repo,
        &[
            "config",
            "--add",
            "remote.origin.fetch",
            "+refs/heads/*:refs/remotes/origin/*",
        ],
    );
    assert!(plan().is_err());
    assert!(session.perform_operation(PushRef(remove.clone())).is_err());
    git(
        &repo,
        &[
            "config",
            "--replace-all",
            "remote.origin.fetch",
            "+refs/heads/release/*:refs/remotes/origin/*",
        ],
    );
    session.perform_operation(PushRef(remove)).unwrap();
    assert!(git(&remote, &["branch", "--list", "release/build"]).is_empty());
    assert_eq!(
        git(&remote, &["rev-parse", "refs/heads/build"]),
        git(&repo, &["rev-parse", "HEAD"])
    );
}

#[test]
fn remote_ref_deletion_requires_the_reviewed_branch_or_annotated_tag_object() {
    use bushlark_core::RemoteRefAction;
    let fixture = Fixture::new();
    let repo = fixture.repo("remote-refs", "main");
    let remote = fixture.0.join("origin.git");
    git(&fixture.0, &["init", "--bare", "--template=", "origin.git"]);
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    commit_file(&repo, "base", "body", "original");
    git(&repo, &["tag", "-a", "published", "-m", "keep annotation"]);
    git(&repo, &["push", "origin", "main", "main:topic"]);
    let (session, _) = open("remote-refs", &repo);
    let reference = |name: &str| {
        session
            .read_history_refs()
            .unwrap()
            .refs
            .into_iter()
            .find(|r| r.id == name)
            .unwrap()
    };
    let tag = reference("refs/tags/published");
    assert_ne!(tag.oid, tag.object_oid);
    let push = session
        .plan_remote_ref("origin", &tag, RemoteRefAction::PushTag)
        .unwrap();
    session.perform_operation(PushRef(push)).unwrap();
    let deletion =
        |id: &str| session.plan_remote_ref("origin", &reference(id), RemoteRefAction::Delete);
    assert!(deletion("refs/remotes/origin/main").is_err());
    let topic = PushRef(deletion("refs/remotes/origin/topic").unwrap());
    let remove = PushRef(deletion("refs/tags/published").unwrap());
    git(&remote, &["update-ref", "refs/tags/published", &tag.oid]);
    assert!(session.perform_operation(remove.clone()).is_err());
    assert_eq!(
        git(&remote, &["rev-parse", "refs/tags/published"]).trim(),
        tag.oid
    );
    git(
        &remote,
        &["update-ref", "refs/tags/published", &tag.object_oid],
    );
    session.perform_operation(remove).unwrap();
    assert!(git(&remote, &["tag", "-l"]).is_empty());
    commit_file(&repo, "new", "moved", "changed");
    git(&repo, &["push", "origin", "main"]);
    git(
        &remote,
        &["update-ref", "refs/heads/topic", "refs/heads/main"],
    );
    assert!(session.perform_operation(topic).is_err());
    git(&repo, &["fetch", "origin"]);
    session
        .perform_operation(PushRef(deletion("refs/remotes/origin/topic").unwrap()))
        .unwrap();
    assert!(git(&remote, &["branch", "--list", "topic"]).is_empty());
    session
        .perform_operation(DeleteTag {
            name: tag.name.clone(),
            oid: tag.object_oid.clone(),
        })
        .unwrap();
    let restore = RestoreTag {
        name: tag.name.clone(),
        oid: tag.object_oid.clone(),
    };
    git(&repo, &["tag", "published"]);
    assert!(session.perform_operation(restore.clone()).is_err());
    assert_eq!(
        git(&repo, &["rev-parse", "refs/tags/published"]),
        git(&repo, &["rev-parse", "HEAD"])
    );
    git(&repo, &["tag", "-d", "published"]);
    session.perform_operation(restore).unwrap();
    assert_eq!(reference(&tag.id).object_oid, tag.object_oid);
}

#[test]
fn updating_branches_only_fast_forwards_available_unchanged_branches() {
    use bushlark_core::BranchUpdate;
    let fixture = Fixture::new();
    let repo = fixture.repo("branches", "main");
    let remote = fixture.0.join("remote.git");
    git(&fixture.0, &["init", "--bare", "--template=", "remote.git"]);
    commit_file(&repo, "keep", "base\n", "start");
    let base = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&repo, &["push", "-u", "origin", "main"]);
    for branch in ["idle", "busy", "diverged", "modified"] {
        git(&repo, &["branch", "--track", branch, "origin/main"]);
    }
    let linked = fixture.0.join("linked");
    git(
        &repo,
        &["worktree", "add", "-q", linked.to_str().unwrap(), "busy"],
    );
    fs::write(linked.join("keep"), "linked draft\n").unwrap();
    git(&repo, &["switch", "diverged"]);
    commit_file(&repo, "private", "local", "private");
    let diverged = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["switch", "-c", "producer", "main"]);
    commit_file(&repo, "upstream", "public", "published");
    let newer = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["push", "origin", "HEAD:main"]);
    git(&repo, &["switch", "main"]);
    git(&repo, &["update-ref", "refs/remotes/origin/main", &base]);
    fs::write(repo.join("keep"), "current draft\n").unwrap();
    let (session, start) = open("batch", &repo);
    let waiting = session.tracked_branches().unwrap();
    git(&repo, &["branch", "--unset-upstream", "modified"]);
    let report = session
        .update_branches(&start.head, &waiting)
        .unwrap()
        .into_iter()
        .collect::<std::collections::HashMap<_, _>>();
    assert!(matches!(report["idle"], BranchUpdate::Updated));
    assert!(matches!(report["main"], BranchUpdate::Updated));
    assert!(matches!(report["busy"], BranchUpdate::InUse));
    assert!(matches!(report["modified"], BranchUpdate::Changed));
    assert!(matches!(report["diverged"], BranchUpdate::Diverged));
    assert!(matches!(report["producer"], BranchUpdate::NoUpstream));
    assert_eq!(git(&repo, &["rev-parse", "main"]), newer);
    assert_eq!(git(&repo, &["rev-parse", "idle"]), newer);
    assert_eq!(git(&repo, &["rev-parse", "busy"]).trim(), base);
    assert_eq!(git(&repo, &["rev-parse", "modified"]).trim(), base);
    assert_eq!(git(&repo, &["rev-parse", "diverged"]), diverged);
    assert_eq!(
        fs::read_to_string(repo.join("keep")).unwrap(),
        "current draft\n"
    );
    assert_eq!(
        fs::read_to_string(linked.join("keep")).unwrap(),
        "linked draft\n"
    );
}

#[test]
fn whole_tree_stash_preserves_untracked_and_ignored_replacement_directories() {
    for (keep_index, ignored) in [(false, false), (false, true), (true, true)] {
        let fixture = Fixture::new();
        let repo = fixture.repo("stash-overlap", "main");
        commit_file(&repo, ".gitignore", "file/ignored\n", "ignore private file");
        if keep_index {
            fs::write(repo.join("file"), "staged").unwrap();
            git(&repo, &["add", "file"]);
            fs::remove_file(repo.join("file")).unwrap();
        } else {
            commit_file(&repo, "file", "base", "tracked file");
            git(&repo, &["rm", "file"]);
        }
        fs::create_dir(repo.join("file")).unwrap();
        let child = repo.join(if ignored {
            "file/ignored"
        } else {
            "file/child"
        });
        fs::write(&child, "private").unwrap();
        let (session, summary) = open("stash-overlap", &repo);
        let index = git(&repo, &["write-tree"]);
        let result = session.perform_operation(StashPush {
            message: "test".into(),
            include_untracked: false,
            keep_index,
            file_ids: Vec::new(),
        });
        assert_eq!(fs::read_to_string(child).unwrap(), "private");
        assert_eq!(result.unwrap_err().code, "action_unavailable");
        assert_eq!(session.read_status().unwrap().head, summary.head);
        assert_eq!(git(&repo, &["write-tree"]), index);
        assert!(git(&repo, &["stash", "list"]).is_empty());
    }
}

#[test]
fn stash_restoration_rejects_overlapping_ignored_files_before_writing_anything() {
    for (incoming, local) in [
        ("secret", "secret"),
        ("secret/file", "secret"),
        ("secret", "secret/child"),
    ] {
        let fixture = Fixture::new();
        let repo = fixture.repo("safety", "main");
        commit_file(&repo, ".gitignore", "secret\n", "ignore");
        for path in ["aa", "zz"] {
            commit_file(&repo, path, "original\n", "base");
            fs::write(repo.join(path), "new\n").unwrap();
        }
        fs::create_dir_all(repo.join(incoming).parent().unwrap()).unwrap();
        fs::write(repo.join(incoming), "incoming").unwrap();
        git(&repo, &["add", "-f", "--", incoming]);
        git(&repo, &["stash", "push", "-m", "test"]);
        fs::create_dir_all(repo.join(local).parent().unwrap()).unwrap();
        fs::write(repo.join(local), "private").unwrap();
        let (session, _) = open("safety", &repo);
        let stash = session.read_repository_info().unwrap().stashes.remove(0);
        let files = session
            .stored_changes(bushlark_core::StoredSource::Stash(stash.clone()))
            .unwrap();
        assert_eq!(files.paths().count(), 3);
        assert!(
            session
                .restore_stored_files(&files, &[true, true, true])
                .is_err()
        );
        for action in [
            StashApply {
                stash: stash.clone(),
                restore_index: true,
                pop: true,
            },
            BranchFromStash {
                stash: stash.clone(),
                name: "restore".into(),
            },
        ] {
            assert_eq!(
                session.perform_operation(action).unwrap_err().code,
                "action_unavailable"
            );
        }
        assert_eq!(fs::read_to_string(repo.join(local)).unwrap(), "private");
        assert_eq!(git(&repo, &["branch", "--show-current"]).trim(), "main");
        assert!(git(&repo, &["status", "--porcelain"]).is_empty());
        assert_eq!(git(&repo, &["rev-parse", "refs/stash"]).trim(), stash.oid);
    }
}

#[test]
fn stash_mode_changes_keep_the_delete_and_create_parts_together() {
    let fixture = Fixture::new();
    let repo = fixture.repo("symlink", "main");
    commit_file(&repo, "file", "content", "base");
    fs::remove_file(repo.join("file")).unwrap();
    std::os::unix::fs::symlink("target", repo.join("file")).unwrap();
    git(&repo, &["stash", "push", "-m", "symlink"]);
    let (session, _) = open("mode", &repo);
    let stash = session.read_repository_info().unwrap().stashes.remove(0);
    let files = session
        .stored_changes(bushlark_core::StoredSource::Stash(stash))
        .unwrap();
    assert_eq!(files.paths().collect::<Vec<_>>(), ["file"]);
    session.restore_stored_files(&files, &[true]).unwrap();
    assert_eq!(
        fs::read_link(repo.join("file")).unwrap().to_str(),
        Some("target")
    );
    assert_eq!(git(&repo, &["show", ":file"]), "content");
}

#[test]
fn push_preview_uses_original_objects_and_does_not_trust_a_different_push_url() {
    let fixture = Fixture::new();
    let repo = fixture.repo("push-preview", "main");
    commit_file(&repo, "base", "base", "base");
    let remote = fixture.0.join("fetch.git");
    let other = fixture.0.join("push.git");
    for path in [&remote, &other] {
        git(
            &fixture.0,
            &["init", "--bare", "--template=", path.to_str().unwrap()],
        );
    }
    git(
        &repo,
        &["remote", "add", "team/origin", remote.to_str().unwrap()],
    );
    git(&repo, &["push", "-u", "team/origin", "main"]);
    git(&repo, &["switch", "-c", "replacement"]);
    commit_file(&repo, "replacement.txt", "other", "replacement");
    git(&repo, &["switch", "main"]);
    commit_file(&repo, "actual.txt", "content", "actual");
    git(&repo, &["replace", "HEAD", "replacement"]);
    let (session, _) = open("preview", &repo);
    let info = session.read_repository_info().unwrap();
    assert_eq!(
        info.remote_branch("team/origin/main"),
        Some((0, "main".into()))
    );
    let preview = session
        .read_push_preview("team/origin", "main", None)
        .unwrap();
    assert_eq!(preview.commits.len(), 1);
    assert_eq!(preview.commits[0].summary, "actual");
    let files = session
        .outgoing_commit_files(&preview.commits[0].oid)
        .unwrap();
    assert_eq!(files[0].path, "actual.txt");
    git(
        &repo,
        &[
            "remote",
            "set-url",
            "--push",
            "team/origin",
            other.to_str().unwrap(),
        ],
    );
    let preview = session
        .read_push_preview("team/origin", "main", None)
        .unwrap();
    assert!(!preview.same_endpoint());
    assert_eq!(preview.commits.len(), 2);
    session
        .perform_operation(Push {
            preview,
            set_upstream: false,
            force_with_lease: false,
        })
        .unwrap();
    assert_eq!(git(&other, &["show", "main:actual.txt"]), "content");
}

#[test]
fn restoring_stash_files_preserves_omitted_paths_and_rejects_new_edits_or_another_stash() {
    let fixture = Fixture::new();
    let repo = fixture.repo("stash-files", "main");
    let path = "a\n*.txt";
    commit_file(&repo, path, "one\n", "first");
    commit_file(&repo, "other", "base\n", "other");
    fs::write(repo.join(path), "changed\n").unwrap();
    fs::write(repo.join("other"), "omit\n").unwrap();
    fs::write(repo.join("binary"), [0, 9, 10, 255]).unwrap();
    let (session, _) = open("stash-files", &repo);
    let stash = |message: &str| {
        session
            .perform_operation(StashPush {
                message: message.into(),
                include_untracked: true,
                keep_index: false,
                file_ids: vec![],
            })
            .unwrap();
        assert!(git(&repo, &["status", "--porcelain"]).is_empty());
    };
    stash("three paths");
    let entry = session.read_repository_info().unwrap().stashes.remove(0);
    let changes = session
        .stored_changes(bushlark_core::StoredSource::Stash(entry.clone()))
        .unwrap();
    let selected = changes.paths().map(|p| p != "other").collect::<Vec<_>>();
    assert_eq!(selected.len(), 3);
    let patch = changes.selected_patch(&selected).unwrap();
    assert!(!patch.contains("+omit") && patch.contains("GIT binary patch"));
    fs::write(repo.join(path), "later\n").unwrap();
    assert!(session.restore_stored_files(&changes, &selected).is_err());
    assert!(!repo.join("binary").exists());
    assert_eq!(fs::read_to_string(repo.join(path)).unwrap(), "later\n");
    git(&repo, &["restore", "--worktree", "--", "."]);
    session.restore_stored_files(&changes, &selected).unwrap();
    assert_eq!(fs::read_to_string(repo.join(path)).unwrap(), "changed\n");
    assert_eq!(fs::read(repo.join("binary")).unwrap(), [0, 9, 10, 255]);
    assert_eq!(fs::read_to_string(repo.join("other")).unwrap(), "base\n");
    assert!(git(&repo, &["diff", "--cached", "--name-only"]).is_empty());
    assert_eq!(git(&repo, &["rev-parse", "refs/stash"]).trim(), entry.oid);
    stash("replaced");
    assert_eq!(
        session
            .restore_stored_files(&changes, &selected)
            .unwrap_err()
            .code,
        "stale_selection"
    );
    let original = session.read_repository_info().unwrap().stashes.remove(1);
    session
        .perform_operation(BranchFromStash {
            stash: original,
            name: "restored".into(),
        })
        .unwrap();
    assert_eq!(git(&repo, &["branch", "--show-current"]).trim(), "restored");
    assert_eq!(fs::read_to_string(repo.join("other")).unwrap(), "omit\n");
    assert_eq!(git(&repo, &["stash", "list"]).lines().count(), 2);
}

#[test]
fn selected_stash_is_literal_and_cannot_drop_a_replaced_entry() {
    let fixture = Fixture::new();
    let repo = fixture.repo("files", "main");
    commit_file(&repo, "*", "one\n", "base");
    commit_file(&repo, "other", "two\n", "other");
    let (session, _) = open("files", &repo);
    fs::write(repo.join("*"), "changed\n").unwrap();
    fs::write(repo.join("other"), "unrelated\n").unwrap();
    git(&repo, &["add", "other"]);
    let files = session.read_status().unwrap().files;
    let selected = files.iter().find(|file| file.path == "*").unwrap();
    let push = StashPush {
        message: "chosen path".into(),
        file_ids: vec![selected.id.clone()],
        include_untracked: false,
        keep_index: false,
    };
    assert_eq!(
        session.perform_operation(push.clone()).unwrap_err().code,
        "action_unavailable"
    );
    git(&repo, &["restore", "--staged", "other"]);
    session.perform_operation(push).unwrap();
    assert_eq!(fs::read_to_string(repo.join("*")).unwrap(), "one\n");
    assert_eq!(
        fs::read_to_string(repo.join("other")).unwrap(),
        "unrelated\n"
    );
    let old = session.read_repository_info().unwrap().stashes.remove(0);
    let diff = session.read_stash_diff(&old).unwrap();
    assert!(diff.contains("+changed") && !diff.contains("unrelated"));

    git(&repo, &["add", "other"]);
    fs::write(repo.join("new"), "untracked\n").unwrap();
    session
        .perform_operation(StashPush {
            message: "with index".into(),
            file_ids: vec![],
            include_untracked: true,
            keep_index: false,
        })
        .unwrap();
    assert!(session.read_status().unwrap().files.is_empty());
    assert_eq!(
        session
            .perform_operation(StashDrop { stash: old.clone() })
            .unwrap_err()
            .code,
        "stale_selection"
    );
    let mut stashes = session.read_repository_info().unwrap().stashes;
    assert_eq!(stashes.len(), 2);
    assert!(
        session
            .read_stash_diff(&stashes[0])
            .unwrap()
            .contains("+untracked")
    );
    session
        .perform_operation(StashApply {
            stash: stashes.remove(0),
            restore_index: true,
            pop: true,
        })
        .unwrap();
    assert_eq!(git(&repo, &["diff", "--cached", "--name-only"]), "other\n");
    assert_eq!(fs::read_to_string(repo.join("new")).unwrap(), "untracked\n");
    session
        .perform_operation(StashApply {
            stash: old.clone(),
            restore_index: false,
            pop: false,
        })
        .unwrap();
    assert_eq!(fs::read_to_string(repo.join("*")).unwrap(), "changed\n");
    session.perform_operation(StashDrop { stash: old }).unwrap();
    assert!(session.read_repository_info().unwrap().stashes.is_empty());
}

#[test]
fn verifies_selected_refs_and_preserves_dirty_or_locked_worktrees() {
    let fixture = Fixture::new();
    let repo = fixture.repo("origin", "main");
    commit_file(&repo, "file", "first", "initial");
    let (session, _) = open("refs", &repo);
    let first = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    session
        .perform_operation(CreateBranch {
            name: "topic".into(),
            start: None,
            switch: true,
        })
        .unwrap();
    session
        .perform_operation(RenameBranch {
            name: "topic".into(),
            new_name: "renamed".into(),
        })
        .unwrap();
    commit_file(&repo, "file", "second", "update");
    session
        .perform_operation(CreateTag {
            name: "release".into(),
            target: Some(first.clone()),
            message: Some("release notes".into()),
        })
        .unwrap();
    assert_eq!(git(&repo, &["cat-file", "-t", "release"]), "tag\n");
    session
        .perform_operation(CheckoutDetached {
            target: "release".into(),
        })
        .unwrap();
    assert_eq!(
        session.read_status().unwrap().head,
        HeadState::Detached { oid: first.clone() }
    );
    let tag_oid = || {
        session
            .read_history_refs()
            .unwrap()
            .refs
            .into_iter()
            .find(|item| item.id == "refs/tags/release")
            .unwrap()
            .object_oid
    };
    let old = tag_oid();
    git(
        &repo,
        &["tag", "-f", "-a", "-m", "new annotation", "release", "HEAD"],
    );
    assert_eq!(
        session
            .perform_operation(DeleteTag {
                name: "release".into(),
                oid: old
            })
            .unwrap_err()
            .code,
        "stale_selection"
    );
    session
        .perform_operation(DeleteTag {
            name: "release".into(),
            oid: tag_oid(),
        })
        .unwrap();
    assert!(git(&repo, &["tag", "--list", "release"]).is_empty());
    session
        .perform_operation(SwitchBranch {
            name: "main".into(),
        })
        .unwrap();
    assert_eq!(
        session
            .perform_operation(DeleteBranch {
                name: "renamed".into(),
                oid: first
            })
            .unwrap_err()
            .code,
        "stale_selection"
    );
    let second = git(&repo, &["rev-parse", "renamed"]).trim().to_owned();
    assert!(
        session
            .perform_operation(DeleteBranch {
                name: "renamed".into(),
                oid: second
            })
            .is_err()
    );
    assert_eq!(git(&repo, &["show", "renamed:file"]), "second");

    let path = fixture.0.join("linked tree").display().to_string();
    session
        .perform_operation(AddWorktree {
            path: path.clone(),
            target: Some("renamed".into()),
            new_branch: None,
        })
        .unwrap();
    session
        .perform_operation(LockWorktree { path: path.clone() })
        .unwrap();
    let info = session.read_repository_info().unwrap();
    assert!(info.worktrees[0].current);
    assert!(info.worktrees[1].locked);
    assert_eq!(info.worktrees[1].branch.as_deref(), Some("renamed"));
    assert!(
        session
            .perform_operation(RemoveWorktree {
                expected: info.worktrees[1].clone()
            })
            .is_err()
    );
    session
        .perform_operation(UnlockWorktree { path: path.clone() })
        .unwrap();
    let destination = fixture.0.join("moved").display().to_string();
    session
        .perform_operation(MoveWorktree {
            path: path.clone(),
            destination: destination.clone(),
        })
        .unwrap();
    assert!(
        session
            .perform_operation(RemoveWorktree {
                expected: info.worktrees[1].clone()
            })
            .is_err()
    );
    let file = fixture.0.join("moved/file");
    fs::write(&file, "local").unwrap();
    let remove = RemoveWorktree {
        expected: session.read_repository_info().unwrap().worktrees.remove(1),
    };
    assert!(session.perform_operation(remove.clone()).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "local");
    fs::write(&file, "second").unwrap();
    let ignored = fixture.0.join("moved/.env");
    let exclude = repo.join(".git/info/exclude");
    fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    fs::write(&exclude, ".env\n").unwrap();
    fs::write(&ignored, "local-only").unwrap();
    assert_eq!(
        session.perform_operation(remove.clone()).unwrap_err().code,
        "action_unavailable"
    );
    assert_eq!(fs::read_to_string(&ignored).unwrap(), "local-only");
    fs::remove_file(ignored).unwrap();
    git(&repo, &["config", "status.showUntrackedFiles", "no"]);
    let untracked = fixture.0.join("moved/private");
    fs::write(&untracked, "draft").unwrap();
    assert_eq!(
        session.perform_operation(remove.clone()).unwrap_err().code,
        "action_unavailable"
    );
    assert_eq!(fs::read_to_string(&untracked).unwrap(), "draft");
    fs::remove_file(untracked).unwrap();
    // Opening the worktree creates two ignored files. A parent ignore rule
    // may hide other user data inside that same directory from git status.
    let config = fixture.0.join("moved/.bushlark");
    fs::create_dir(&config).unwrap();
    fs::write(config.join(".gitignore"), bushlark_core::PROJECT_EXCLUDES).unwrap();
    let workspace = b"{\"bookmarks\":[]}";
    fs::write(config.join("workspace.json"), workspace).unwrap();
    assert!(session.perform_operation(remove).is_err());
    let confirmed = RemoveWorktreeWithSettings {
        expected: session.read_repository_info().unwrap().worktrees.remove(1),
        workspace: workspace.to_vec(),
    };
    fs::write(&exclude, ".env\n.bushlark/\n").unwrap();
    fs::write(config.join("notes"), "private").unwrap();
    assert!(session.perform_operation(confirmed.clone()).is_err());
    assert_eq!(fs::read_to_string(config.join("notes")).unwrap(), "private");
    fs::remove_file(config.join("notes")).unwrap();
    fs::write(config.join("workspace.json"), "edited").unwrap();
    assert!(session.perform_operation(confirmed.clone()).is_err());
    fs::write(config.join("workspace.json"), workspace).unwrap();
    session.perform_operation(confirmed).unwrap();
    assert_eq!(session.read_repository_info().unwrap().worktrees.len(), 1);
}

#[test]
fn preview_and_lease_use_the_destination_and_reject_protected_branches() {
    let fixture = Fixture::new();
    let repo = fixture.repo("local", "topic");
    commit_file(&repo, "file", "one", "initial");
    git(&fixture.0, &["init", "--bare", "--template=", "remote.git"]);
    let bare = fixture.0.join("remote.git");
    let (session, _) = open("push", &repo);
    session
        .perform_operation(AddRemote {
            name: "origin".into(),
            url: "https://user:secret@example.invalid/repo?token=private".into(),
        })
        .unwrap();
    assert_eq!(
        session.read_repository_info().unwrap().remotes[0].url,
        "https://example.invalid/repo"
    );
    assert!(
        session
            .perform_operation(SetRemoteUrl {
                name: "origin".into(),
                url: "ext::invalid".into()
            })
            .is_err()
    );
    session
        .perform_operation(SetRemoteUrl {
            name: "origin".into(),
            url: bare.display().to_string(),
        })
        .unwrap();
    let preview_for = |target: &str| session.read_push_preview("origin", "topic", Some(target));
    let push = |preview, force_with_lease| Push {
        preview,
        set_upstream: true,
        force_with_lease,
    };
    for target in ["main", "master"] {
        assert_eq!(
            session
                .perform_operation(push(preview_for(target).unwrap(), true))
                .unwrap_err()
                .code,
            "action_unavailable"
        );
    }
    for target in ["review:main", "--mirror"] {
        assert_eq!(preview_for(target).unwrap_err().code, "invalid_request");
    }
    assert!(git(&bare, &["for-each-ref"]).is_empty());
    session
        .perform_operation(push(preview_for("review").unwrap(), false))
        .unwrap();
    let stale_source = preview_for("review").unwrap();
    commit_file(&repo, "file", "two", "outgoing");
    assert_eq!(
        session
            .perform_operation(push(stale_source, true))
            .unwrap_err()
            .code,
        "stale_selection"
    );
    let upstream = session.read_repository_info().unwrap().upstream.unwrap();
    assert_eq!(upstream.name, "origin/review");
    assert_eq!((upstream.ahead, upstream.behind), (1, 0));
    let preview = preview_for("review").unwrap();
    assert_eq!(preview.commits.len(), 1);
    assert_eq!(preview.commits[0].summary, "outgoing");
    git(&fixture.0, &["init", "--bare", "--template=", "other.git"]);
    let other = fixture.0.join("other.git");
    git(
        &repo,
        &[
            "remote",
            "set-url",
            "--push",
            "origin",
            other.to_str().unwrap(),
        ],
    );
    assert_eq!(
        session
            .perform_operation(push(preview.clone(), true))
            .unwrap_err()
            .code,
        "stale_selection"
    );
    assert!(git(&other, &["for-each-ref"]).is_empty());
    git(&repo, &["config", "--unset", "remote.origin.pushurl"]);
    session.perform_operation(push(preview, true)).unwrap();
    assert_eq!(git(&bare, &["show", "review:file"]), "two");
    let stale_destination = preview_for("review").unwrap();
    git(&bare, &["update-ref", "refs/heads/review", "review~1"]);
    assert!(
        session
            .perform_operation(push(stale_destination.clone(), true))
            .is_err()
    );
    assert_eq!(git(&bare, &["show", "review:file"]), "one");
    session
        .perform_operation(Fetch {
            remote: Some("origin".into()),
        })
        .unwrap();
    assert_eq!(
        session
            .perform_operation(push(stale_destination, true))
            .unwrap_err()
            .code,
        "stale_selection"
    );
    assert_eq!(git(&bare, &["show", "review:file"]), "one");
    session
        .perform_operation(TrackBranch {
            name: "local-review".into(),
            remote_branch: "origin/review".into(),
        })
        .unwrap();
    session
        .perform_operation(push(preview_for("review").unwrap(), false))
        .unwrap();
    let pull = |mode| Pull {
        remote: "origin".into(),
        branch: "review".into(),
        mode,
    };
    session
        .perform_operation(pull(PullMode::FastForwardOnly))
        .unwrap();
    assert_eq!(fs::read_to_string(repo.join("file")).unwrap(), "two");
    session
        .perform_operation(CreateTag {
            name: "v1".into(),
            target: None,
            message: None,
        })
        .unwrap();
    git(
        &repo,
        &[
            "config",
            "remote.origin.push",
            "+refs/tags/v1:refs/heads/main",
        ],
    );
    let tag = session
        .read_history_refs()
        .unwrap()
        .refs
        .into_iter()
        .find(|r| r.id == "refs/tags/v1")
        .unwrap();
    let push_tag = PushRef(
        session
            .plan_remote_ref("origin", &tag, bushlark_core::RemoteRefAction::PushTag)
            .unwrap(),
    );
    git(&repo, &["config", "remote.origin.mirror", "true"]);
    assert!(session.perform_operation(push_tag.clone()).is_err());
    assert!(
        session
            .perform_operation(push(preview_for("new").unwrap(), false))
            .is_err()
    );
    git(&repo, &["config", "--unset", "remote.origin.mirror"]);
    session.perform_operation(push_tag).unwrap();
    assert_eq!(git(&bare, &["show", "v1:file"]), "two");
    assert_eq!(
        git(
            &bare,
            &["for-each-ref", "--format=%(refname)", "refs/heads/"]
        ),
        "refs/heads/review\n"
    );
}

#[test]
fn divergent_pull_respects_the_chosen_mode_and_squash_keeps_head() {
    let fixture = Fixture::new();
    let repo = fixture.repo("pull", "main");
    git(
        &fixture.0,
        &["init", "--bare", "--template=", "upstream.git"],
    );
    let (session, _) = open("pull", &repo);
    commit_file(&repo, "file", "base", "base");
    git(&repo, &["branch", "local"]);
    commit_file(&repo, "upstream", "theirs", "upstream");
    session
        .perform_operation(AddRemote {
            name: "origin".into(),
            url: fixture.0.join("upstream.git").display().to_string(),
        })
        .unwrap();
    session
        .perform_operation(Push {
            preview: session.read_push_preview("origin", "main", None).unwrap(),
            set_upstream: false,
            force_with_lease: false,
        })
        .unwrap();
    git(&repo, &["switch", "local"]);
    commit_file(&repo, "local", "ours", "local");
    let pull = |mode| Pull {
        remote: "origin".into(),
        branch: "main".into(),
        mode,
    };
    let local = git(&repo, &["rev-parse", "HEAD"]);
    assert!(
        session
            .perform_operation(pull(PullMode::FastForwardOnly))
            .is_err()
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), local);
    for (branch, mode) in [
        ("merged", PullMode::Merge),
        ("rebased", PullMode::Rebase),
        ("squashed", PullMode::Squash),
    ] {
        session
            .perform_operation(CreateBranch {
                name: branch.into(),
                start: Some("local".into()),
                switch: true,
            })
            .unwrap();
        session.perform_operation(pull(mode)).unwrap();
        assert_eq!(fs::read_to_string(repo.join("upstream")).unwrap(), "theirs");
        assert_eq!(fs::read_to_string(repo.join("local")).unwrap(), "ours");
        match mode {
            PullMode::Merge => assert_eq!(
                git(&repo, &["rev-parse", "HEAD^2"]),
                git(&repo, &["rev-parse", "main"])
            ),
            PullMode::Rebase => assert_eq!(
                git(&repo, &["rev-parse", "HEAD^"]),
                git(&repo, &["rev-parse", "main"])
            ),
            PullMode::Squash => {
                assert_eq!(git(&repo, &["rev-parse", "HEAD"]), local);
                assert_eq!(
                    git(&repo, &["diff", "--cached", "--name-only"]),
                    "upstream\n"
                );
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn switching_merging_and_rebasing_never_overwrite_an_ignored_file() {
    use bushlark_core::{IntegrationAction, MergeMode};
    let fixture = Fixture::new();
    let root = fixture.repo("ignored", "main");
    commit_file(&root, ".gitignore", "local-only\n", "ignore local data");
    git(&root, &["switch", "-qc", "feature"]);
    let local = root.join("local-only");
    fs::write(&local, "tracked").unwrap();
    git(&root, &["add", "-f", "local-only"]);
    git(&root, &["commit", "-qm", "track file"]);
    git(&root, &["switch", "-q", "main"]);
    fs::write(&local, "private").unwrap();
    let (session, summary) = open("ignored", &root);
    assert!(
        session
            .perform_operation(SwitchBranch {
                name: "feature".into()
            })
            .is_err()
    );
    assert_eq!(fs::read_to_string(&local).unwrap(), "private");
    for operation in [
        IntegrationAction::Merge {
            target: "feature".into(),
            mode: MergeMode::Default,
        },
        IntegrationAction::Rebase {
            options: Default::default(),
            target: "feature".into(),
        },
    ] {
        assert!(session.integrate(&summary.head, operation).is_err());
        assert_eq!(fs::read_to_string(&local).unwrap(), "private");
        assert_eq!(session.read_status().unwrap().head, summary.head);
    }
    commit_file(&root, "local-commit", "independent", "diverge");
    let head = session.read_status().unwrap().head;
    let merge = IntegrationAction::Merge {
        target: "feature".into(),
        mode: MergeMode::Default,
    };
    let result = session.integrate(&head, merge);
    assert_eq!(fs::read_to_string(&local).unwrap(), "private");
    assert_eq!(result.unwrap_err().code, "action_unavailable");
    assert_eq!(session.read_status().unwrap().head, head);
}
