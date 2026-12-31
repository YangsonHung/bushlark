use super::{Fixture, SystemGit, commit_file, fs, git, open};
use bushlark_core::{CloneOptions, clone_repository, clone_with_options};
use std::os::unix::fs::symlink;

#[test]
fn nested_discovery_stays_within_depth_and_skips_links_and_build_output() {
    let fixture = Fixture::new();
    let repo = fixture.repo("parent", "main");
    fs::create_dir_all(repo.join("a/b/c")).unwrap();
    let nested = fixture.repo("parent/a/b/c/d", "main");
    fixture.repo("parent/a/b/c/d/deeper", "main");
    fixture.repo("parent/target", "main");
    fixture.repo("parent/node_modules", "main");
    let other = fixture.repo("outside", "main");
    symlink(&other, repo.join("linked")).unwrap();
    fs::create_dir(repo.join("fake")).unwrap();
    symlink(other.join(".git"), repo.join("fake/.git")).unwrap();
    fs::create_dir(repo.join("broken")).unwrap();
    fs::write(repo.join("broken/.git"), "invalid").unwrap();
    let (session, _) = open("nested", &repo);
    assert_eq!(session.nested_repositories().unwrap(), [nested]);
}

#[test]
fn shallow_clone_can_be_completed_only_from_a_named_remote() {
    let fixture = Fixture::new();
    let repo = fixture.repo("source", "main");
    commit_file(&repo, "one", "1", "first");
    commit_file(&repo, "two", "2", "last");
    git(&fixture.0, &["clone", "--bare", "source", "source.git"]);
    let remote = fixture.0.join("source.git");
    let copy = fixture.0.join("shallow");
    let clone = |depth| {
        clone_with_options(
            &SystemGit,
            remote.to_str().unwrap(),
            &copy,
            CloneOptions {
                depth: Some(depth),
                recursive: false,
            },
        )
    };
    assert_eq!(clone(0).unwrap_err().code, "invalid_request");
    clone(1).unwrap();
    let (session, _) = open("shallow", &copy);
    assert!(session.is_shallow().unwrap());
    assert_eq!(git(&copy, &["rev-list", "--count", "HEAD"]), "1\n");
    assert_eq!(
        session.unshallow("--all").unwrap_err().code,
        "stale_selection"
    );
    assert_eq!(
        session
            .unshallow(remote.to_str().unwrap())
            .unwrap_err()
            .code,
        "stale_selection"
    );
    session.unshallow("origin").unwrap();
    assert!(!session.is_shallow().unwrap());
    assert_eq!(git(&copy, &["rev-list", "--count", "HEAD"]), "2\n");
}

#[test]
fn recursive_clone_and_selected_submodule_update_preserve_literal_paths() {
    let fixture = Fixture::new();
    let source = fixture.repo("source", "main");
    let child = fixture.repo("child", "main");
    commit_file(&child, "file", "content", "first");
    git(&fixture.0, &["clone", "--bare", "child", "child.git"]);
    let child_url = fixture.0.join("child.git");
    for (name, path) in [("first", "modules/*"), ("second", "modules/other")] {
        git(
            &source,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "--name",
                name,
                "--",
                child_url.to_str().unwrap(),
                path,
            ],
        );
    }
    git(&source, &["commit", "-qm", "modules"]);
    git(&fixture.0, &["clone", "--bare", "source", "source.git"]);
    let remote = fixture.0.join("source.git");
    let flat = fixture.0.join("flat");
    clone_repository(&SystemGit, remote.to_str().unwrap(), &flat).unwrap();
    let (flat_session, _) = open("default", &flat);
    let modules = flat_session.submodules().unwrap();
    assert_eq!(modules.len(), 2);
    assert!(modules.iter().all(|entry| entry.current_oid.is_none()));
    assert!(flat_session.open_submodule(&modules[0]).is_err());
    let copy = fixture.0.join("copy");
    clone_with_options(
        &SystemGit,
        remote.to_str().unwrap(),
        &copy,
        CloneOptions {
            depth: None,
            recursive: true,
        },
    )
    .unwrap();
    let (session, _) = open("recursive", &copy);
    assert_eq!(
        session.nested_repositories().unwrap(),
        [copy.join("modules/*"), copy.join("modules/other")]
    );
    let modules = session.submodules().unwrap();
    assert_eq!(modules.len(), 2);
    let (opened, _) = session.open_submodule(&modules[0]).unwrap();
    assert_eq!(opened.root(), copy.join("modules/*"));
    git(
        &copy.join("modules/*"),
        &["remote", "set-url", "origin", "stale"],
    );
    git(
        &copy.join("modules/other"),
        &["remote", "set-url", "origin", "keep"],
    );
    session
        .perform_operation(bushlark_core::RepositoryOperation::SyncSubmodule(
            modules[0].clone(),
        ))
        .unwrap();
    assert_eq!(
        git(&copy.join("modules/*"), &["remote", "get-url", "origin"]).trim(),
        child_url.to_str().unwrap()
    );
    assert_eq!(
        git(
            &copy.join("modules/other"),
            &["remote", "get-url", "origin"]
        ),
        "keep\n"
    );
    assert!(
        modules
            .iter()
            .all(|entry| entry.current_oid.as_ref() == Some(&entry.expected_oid))
    );
    git(&copy, &["submodule", "deinit", "--all"]);
    assert_eq!(opened.read_status().unwrap_err().code, "stale_worktree");
    assert_eq!(
        opened
            .perform_operation(bushlark_core::RepositoryOperation::CreateBranch {
                name: "only-in-child".into(),
                start: None,
                switch: false,
            })
            .unwrap_err()
            .code,
        "stale_worktree"
    );
    assert!(git(&copy, &["branch", "--list", "only-in-child"]).is_empty());
    opened.close();
    git(&copy, &["config", "submodule.first.update", "!false"]);
    let selected = session.submodules().unwrap().remove(0);
    assert_eq!(selected.path, "modules/*");
    session.update_submodule(&selected).unwrap();
    assert_eq!(
        fs::read_to_string(copy.join("modules/*/file")).unwrap(),
        "content"
    );
    assert!(!copy.join("modules/other/file").exists());
    assert_eq!(
        session.update_submodule(&selected).unwrap_err().code,
        "stale_selection"
    );
    fs::create_dir(copy.join("vendor")).unwrap();
    fs::write(copy.join("vendor/local"), "private").unwrap();
    for url in [
        "https://user:secret@example.invalid/repo",
        "http://token@example.invalid/repo",
    ] {
        let result = session.perform_operation(bushlark_core::RepositoryOperation::AddSubmodule {
            url: url.into(),
            path: "vendor/private".into(),
        });
        assert_eq!(result.unwrap_err().code, "invalid_request");
    }
    assert!(git(&copy, &["diff", "--cached", "--name-only"]).is_empty());
    session
        .perform_operation(bushlark_core::RepositoryOperation::AddSubmodule {
            url: child_url.to_string_lossy().into_owned(),
            path: "vendor/*".into(),
        })
        .unwrap();
    assert_eq!(
        git(&copy, &["diff", "--cached", "--name-only"]),
        ".gitmodules\nvendor/*\n"
    );
}

#[test]
fn submodule_checkout_preserves_ignored_and_untracked_files() {
    let fixture = Fixture::new();
    let source = fixture.repo("source", "main");
    let child = fixture.repo("child", "main");
    commit_file(
        &child,
        ".gitignore",
        "secret.txt\ncache/\nspare.log\n",
        "ignore secrets",
    );
    fs::write(child.join("secret.txt"), "tracked").unwrap();
    fs::write(child.join("cache"), "file replaces directory").unwrap();
    fs::write(child.join("new"), "tracked").unwrap();
    git(&child, &["add", "-f", "secret.txt", "cache", "new"]);
    git(&child, &["commit", "-qm", "track previously ignored files"]);
    git(&fixture.0, &["clone", "--bare", "child", "child.git"]);
    let remote = fixture.0.join("child.git");
    git(
        &source,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "--",
            remote.to_str().unwrap(),
            "module",
        ],
    );
    git(&source, &["commit", "-qm", "module"]);
    let module = source.join("module");
    git(&module, &["switch", "--detach", "HEAD~1"]);
    let (session, _) = open("source", &source);
    let selected = session.submodules().unwrap().remove(0);
    for path in ["secret.txt", "new", "cache/ignored"] {
        let local = module.join(path);
        fs::create_dir_all(local.parent().unwrap()).unwrap();
        fs::write(&local, "local-only").unwrap();
        assert_eq!(
            session.update_submodule(&selected).unwrap_err().code,
            "action_unavailable",
            "{path}"
        );
        assert_eq!(fs::read_to_string(&local).unwrap(), "local-only");
        assert_eq!(
            session.submodules().unwrap(),
            std::slice::from_ref(&selected)
        );
        fs::remove_file(local).unwrap();
    }
    fs::write(module.join("spare.log"), "keep me").unwrap();
    session.update_submodule(&selected).unwrap();
    assert_eq!(
        fs::read_to_string(module.join("spare.log")).unwrap(),
        "keep me"
    );
    assert_eq!(
        fs::read_to_string(module.join("secret.txt")).unwrap(),
        "tracked"
    );
}
