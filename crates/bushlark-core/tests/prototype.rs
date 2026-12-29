use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use bushlark_core::{
    HeadState, HistoryFilters, HistoryRefKind, HistoryRow, RebaseAction, RebaseActionOutcome,
    RebaseState, RowEdge, StageHunkOutcome, SystemGit, WorktreeSession, WorktreeSummary,
    clone_repository, initialize_repository,
};

const GIT: &str = "/usr/bin/git";
const TRASH: &str = "/usr/bin/trash";
static FIXTURE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        loop {
            let id = FIXTURE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("bushlark-test-{}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path.canonicalize().unwrap()),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => panic!("could not create a Git fixture: {error}"),
            }
        }
    }

    fn repo(&self, name: &str, branch: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir(&path).unwrap();
        git(
            &path,
            &["init", "--quiet", "--template=", "--initial-branch", branch],
        );
        git(&path, &["config", "user.name", "Bushlark Fixture"]);
        git(&path, &["config", "user.email", "fixture@example.invalid"]);
        git(&path, &["config", "commit.gpgSign", "false"]);
        git(&path, &["config", "core.hooksPath", "/dev/null"]);
        git(&path, &["config", "rerere.enabled", "false"]);
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        match Command::new(TRASH).arg(&self.0).status() {
            Ok(status) if status.success() => {}
            failure => eprintln!("Could not trash fixture {} ({failure:?})", self.0.display()),
        }
    }
}

fn git_command(path: &Path) -> Command {
    let mut command = Command::new(GIT);
    command
        .arg("--literal-pathspecs")
        .arg("-C")
        .arg(path)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_SEQUENCE_EDITOR", "/usr/bin/true");
    command
}

fn git(path: &Path, args: &[&str]) -> String {
    let output = git_command(path).args(args).output().unwrap();
    assert_git_success(args, &output);
    String::from_utf8(output.stdout).unwrap()
}

fn assert_git_success(args: &[&str], output: &Output) {
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn open(id: &str, path: &Path) -> (WorktreeSession, WorktreeSummary) {
    WorktreeSession::open(id.into(), path, Arc::new(SystemGit)).unwrap()
}

#[test]
fn initializes_and_clones_selected_empty_destinations() {
    let fixture = Fixture::new();
    let created = fixture.0.join("new repository");
    initialize_repository(&SystemGit, &created).unwrap();
    let (_, summary) = open("created", &created);
    assert_eq!(summary.root_path, created.to_str().unwrap());
    assert_eq!(
        summary.head,
        HeadState::Unborn {
            branch: "main".into()
        }
    );

    let source = fixture.repo("source repository", "main");
    commit_file(&source, "notes.txt", "source content\n", "root");
    let cloned = fixture.0.join("cloned repository");
    clone_repository(&SystemGit, source.to_str().unwrap(), &cloned).unwrap();
    let (_, summary) = open("cloned", &cloned);
    assert_eq!(summary.root_path, cloned.to_str().unwrap());
    assert_eq!(
        summary.head,
        HeadState::Attached {
            branch: "main".into(),
            oid: git(&source, &["rev-parse", "HEAD"]).trim().into(),
        },
    );
    assert_eq!(
        fs::read_to_string(cloned.join("notes.txt")).unwrap(),
        "source content\n"
    );

    let occupied = fixture.0.join("existing files");
    fs::create_dir(&occupied).unwrap();
    let existing_file = occupied.join("notes.txt");
    fs::write(&existing_file, "existing content\n").unwrap();
    assert_eq!(
        initialize_repository(&SystemGit, &occupied)
            .unwrap_err()
            .code,
        "invalid_request"
    );
    assert_eq!(
        clone_repository(&SystemGit, source.to_str().unwrap(), &occupied)
            .unwrap_err()
            .code,
        "invalid_request"
    );
    assert!(!occupied.join(".git").exists());
    assert_eq!(
        fs::read_to_string(existing_file).unwrap(),
        "existing content\n"
    );
}

#[test]
fn distinguishes_worktree_head_states_and_rejects_other_directories() {
    let fixture = Fixture::new();
    let repo = fixture.repo("main repo", "main");
    let (unborn, summary) = open("unborn", &repo);
    assert_eq!(summary.root_path, repo.to_str().unwrap());
    assert_eq!(
        summary.head,
        HeadState::Unborn {
            branch: "main".into()
        }
    );
    assert!(summary.git_version.starts_with("git version "));
    assert_eq!(
        unborn.read_history_page(None, None).unwrap_err().code,
        "action_unavailable"
    );

    git(&repo, &["commit", "--allow-empty", "-qm", "root"]);
    let oid = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    let subtree = repo.join("nested");
    fs::create_dir(&subtree).unwrap();
    let (_, summary) = open("attached", &subtree);
    assert_eq!(summary.root_path, repo.to_str().unwrap());
    assert_eq!(
        summary.head,
        HeadState::Attached {
            branch: "main".into(),
            oid: oid.clone()
        }
    );

    let linked = fixture.0.join("linked repo");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "--quiet",
            "--detach",
            linked.to_str().unwrap(),
        ],
    );
    let (_, summary) = open("linked", &linked);
    assert_eq!(summary.root_path, linked.to_str().unwrap());
    assert_eq!(summary.head, HeadState::Detached { oid });

    for directory in [&fixture.0, &fixture.0.join("bare repo")] {
        if directory != &fixture.0 {
            fs::create_dir(directory).unwrap();
            git(directory, &["init", "--bare", "--quiet", "--template="]);
        }
        let result = WorktreeSession::open("invalid".into(), directory, Arc::new(SystemGit));
        assert_eq!(result.err().unwrap().code, "not_worktree");
    }

    fs::write(repo.join(".git/refs/heads/main"), "broken ref\n").unwrap();
    let result = WorktreeSession::open("broken".into(), &repo, Arc::new(SystemGit));
    assert_eq!(result.err().unwrap().code, "git_failed");
}

#[test]
fn reads_untracked_files_in_new_directories_without_enabling_staging() {
    let fixture = Fixture::new();
    let repo = fixture.repo("untracked diff", "main");
    fs::create_dir(repo.join("new")).unwrap();
    fs::write(repo.join("new/note.txt"), "Untracked content\n").unwrap();
    fs::write(repo.join("-"), "Dash file content\n").unwrap();

    let (session, _) = open("untracked diff", &repo);
    let status = session.read_status().unwrap();
    for (path, added_line) in [
        ("new/note.txt", "+Untracked content\n"),
        ("-", "+Dash file content\n"),
    ] {
        let entry = status.files.iter().find(|file| file.path == path).unwrap();
        let diff = session.read_diff(&entry.id).unwrap();
        assert!(diff.unstaged_text.contains(added_line));
        assert!(diff.staged_text.is_empty());
        assert!(diff.selection.is_none());
    }
}

#[test]
fn history_stream_pins_head_and_preserves_connections_at_real_page_boundaries() {
    let fixture = Fixture::new();
    let repo = fixture.repo("history", "main");
    import_merge_history(&repo);

    let reference = git(&repo, &["rev-list", "--topo-order", "HEAD", "--"]);
    let expected = reference.lines().collect::<Vec<_>>();
    let (session, _) = open("history", &repo);
    let first = session.read_history_page(None, None).unwrap();
    let pinned = first.head_oid.clone();
    let history_id = first.history_id.clone();
    assert_eq!(first.rows.len(), 200);
    assert!(!first.exhausted);
    assert!(session.claim_history_timing(&history_id).unwrap());
    assert!(!session.claim_history_timing(&history_id).unwrap());

    git(&repo, &["commit", "--allow-empty", "-qm", "new HEAD"]);
    let mut rows = first.rows;
    loop {
        let page = session.read_history_page(Some(&history_id), None).unwrap();
        assert_eq!(page.head_oid, pinned);
        assert!(page.rows.len() <= 200);
        rows.extend(page.rows);
        if page.exhausted {
            break;
        }
    }
    assert!(rows.len() > 1_000);
    assert_eq!(
        rows.iter().map(|row| row.oid.as_str()).collect::<Vec<_>>(),
        expected
    );
    assert_eq!(rows[0].parent_oids.len(), 2);
    for pair in rows.windows(2) {
        assert_lanes_connect(&pair[0], &pair[1]);
    }
    assert!(rows[200].segments.iter().any(|segment| {
        segment.from_edge == RowEdge::Top && segment.to_edge == RowEdge::Bottom
    }));

    session.read_status().unwrap();
    assert_eq!(
        session
            .read_history_page(Some(&history_id), None)
            .unwrap_err()
            .code,
        "stale_history"
    );
    let next = session.read_history_page(None, None).unwrap();
    assert_ne!(next.head_oid, pinned);
    assert_ne!(next.history_id, history_id);

    session.close();
    assert_eq!(session.read_status().unwrap_err().code, "stale_worktree");
}

#[test]
fn validates_reference_scopes_and_pins_their_own_pagination() {
    let fixture = Fixture::new();
    let repo = fixture.repo("history refs", "main");
    import_merge_history(&repo);
    git(
        &repo,
        &[
            "update-ref",
            "refs/remotes/origin/topic",
            "refs/heads/topic",
        ],
    );
    git(
        &repo,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/topic",
        ],
    );
    git(
        &repo,
        &[
            "tag",
            "-a",
            "-m",
            "Annotated fixture tag",
            "topic",
            "refs/heads/topic",
        ],
    );
    git(
        &repo,
        &[
            "tag",
            "-a",
            "-m",
            "Nested fixture tag",
            "nested",
            "refs/tags/topic",
        ],
    );
    git(&repo, &["tag", "tree-only", "HEAD^{tree}"]);

    let file = repo.join("notes.txt");
    fs::write(&file, "staged\n").unwrap();
    git(&repo, &["add", "--", "notes.txt"]);
    fs::write(&file, "working tree\n").unwrap();
    let staged = git(&repo, &["ls-files", "--stage"]);
    let head = git(&repo, &["rev-parse", "HEAD"]);

    let (session, summary) = open("history refs", &repo);
    let references = session.read_history_refs().unwrap();
    assert_eq!(references.worktree_id, summary.worktree_id);
    assert_eq!(
        references
            .refs
            .iter()
            .map(|reference| (
                reference.id.as_str(),
                reference.name.as_str(),
                &reference.kind
            ))
            .collect::<Vec<_>>(),
        [
            ("refs/heads/main", "main", &HistoryRefKind::Local),
            ("refs/heads/topic", "topic", &HistoryRefKind::Local),
            (
                "refs/remotes/origin/topic",
                "origin/topic",
                &HistoryRefKind::Remote
            ),
            ("refs/tags/nested", "nested", &HistoryRefKind::Tag),
            ("refs/tags/topic", "topic", &HistoryRefKind::Tag),
        ],
    );
    let topic = &references.refs[1];
    assert_ne!(topic.oid, head.trim());

    let first = session.read_history_page(None, Some(&topic.id)).unwrap();
    assert_eq!(first.head_oid, topic.oid);
    assert_eq!(first.rows[0].oid, topic.oid);
    assert_eq!(first.rows[0].author_name, "Bushlark Fixture");
    assert_eq!(first.rows[0].committed_at, 1002);
    let expected = git(&repo, &["rev-list", "--topo-order", &topic.oid, "--"]);
    let second_page_oid = expected.lines().nth(200).unwrap();
    assert_eq!(
        session
            .read_commit_details(&first.history_id, second_page_oid)
            .unwrap_err()
            .code,
        "stale_selection"
    );
    assert_eq!(
        session
            .read_history_page(Some(&first.history_id), Some(&topic.id))
            .unwrap_err()
            .code,
        "invalid_request"
    );
    for invalid_ref in ["refs/tags/tree-only", "refs/remotes/origin/HEAD", "topic"] {
        assert_eq!(
            session
                .read_history_page(None, Some(invalid_ref))
                .unwrap_err()
                .code,
            "stale_selection"
        );
    }

    git(&repo, &["update-ref", &topic.id, "HEAD"]);
    assert_eq!(session.read_status().unwrap().head, summary.head);
    let second = session
        .read_history_page(Some(&first.history_id), None)
        .unwrap();
    assert_eq!(second.head_oid, topic.oid);
    assert_eq!(second.rows[0].oid, second_page_oid);
    assert_eq!(
        session
            .read_commit_details(&first.history_id, second_page_oid)
            .unwrap()
            .oid,
        second_page_oid
    );

    let next = session.read_history_page(None, Some(&topic.id)).unwrap();
    assert_ne!(next.head_oid, topic.oid);
    assert_eq!(next.rows[0].oid, next.head_oid);
    assert_eq!(next.head_oid, git(&repo, &["rev-parse", "HEAD"]).trim());
    assert_eq!(
        session
            .read_commit_details(&first.history_id, &topic.oid)
            .unwrap_err()
            .code,
        "stale_history"
    );

    for reference in references
        .refs
        .iter()
        .filter(|reference| reference.kind != HistoryRefKind::Local)
    {
        assert_eq!(reference.oid, topic.oid);
        let first = session
            .read_history_page(None, Some(&reference.id))
            .unwrap();
        assert_eq!(first.head_oid, topic.oid);
        assert_eq!(first.rows[0].oid, topic.oid);
    }
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&repo, &["symbolic-ref", "HEAD"]), "refs/heads/main\n");
    assert_eq!(git(&repo, &["ls-files", "--stage"]), staged);
    assert_eq!(fs::read_to_string(file).unwrap(), "working tree\n");
    session.close();
    assert_eq!(
        session.read_history_refs().unwrap_err().code,
        "stale_worktree"
    );
}

#[test]
fn filters_commit_log_without_rewriting_the_selected_commit_base() {
    let fixture = Fixture::new();
    let repo = fixture.repo("filtered history", "main");
    let tracked = "notes[1].txt";
    let other = "notes1.txt";
    let author = "Alice [UI]";
    let mut stream = String::new();
    let mut commit = |mark: usize, author: &str, edits: &[(&str, &str)]| {
        let time = 1000 + mark;
        writeln!(stream, "commit refs/heads/main\nmark :{mark}").unwrap();
        writeln!(
            stream,
            "author {author} <fixture@example.invalid> {time} +0000"
        )
        .unwrap();
        writeln!(
            stream,
            "committer Fixture <fixture@example.invalid> {time} +0000"
        )
        .unwrap();
        writeln!(stream, "data 7\nfixture").unwrap();
        if mark > 1 {
            writeln!(stream, "from :{}", mark - 1).unwrap();
        }
        for (path, text) in edits {
            writeln!(
                stream,
                "M 100644 inline {path}\ndata {}\n{text}",
                text.len()
            )
            .unwrap();
        }
        stream.push('\n');
    };
    commit(1, author, &[(tracked, "original\n")]);
    commit(2, "Bob", &[(other, "gap context\n")]);
    commit(
        3,
        author,
        &[(tracked, "lower bound\n"), (other, "real selection\n")],
    );
    commit(4, "Alice U", &[(tracked, "exclude by author\n")]);
    commit(5, author, &[(other, "exclude by path\n")]);
    for mark in 6..=205 {
        commit(mark, author, &[(tracked, &format!("matching {mark}\n"))]);
    }
    commit(206, author, &[(tracked, "exclude by upper bound\n")]);
    fast_import(&repo, &stream);
    git(&repo, &["reset", "--hard", "HEAD"]);

    fs::write(repo.join(tracked), "staged content\n").unwrap();
    git(&repo, &["add", "--", tracked]);
    fs::write(repo.join(other), "worktree content\n").unwrap();
    let staged = git(&repo, &["ls-files", "--stage"]);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let gap = git(&repo, &["rev-parse", "HEAD~204"]);

    let filters = HistoryFilters {
        author: Some("ALICE [UI]".into()),
        since: Some(1003),
        until: Some(1205),
        path: Some(tracked.into()),
        ..HistoryFilters::default()
    };
    let expected = git(
        &repo,
        &[
            "log",
            "--format=%H",
            "--topo-order",
            "--parents",
            "--fixed-strings",
            "--regexp-ignore-case",
            "--author=ALICE [UI]",
            "--since-as-filter=@1003 +0000",
            "--until=@1205 +0000",
            "HEAD",
            "--",
            tracked,
        ],
    );

    let (session, _) = open("filtered", &repo);
    let first = session
        .read_history_page_with_filters(None, None, Some(&filters))
        .unwrap();
    assert_eq!(first.rows.len(), 200);
    assert_eq!(first.rows[0].committed_at, 1205);
    assert_eq!(first.head_oid, head.trim());
    assert!(!first.exhausted);
    assert_eq!(
        session
            .read_history_page_with_filters(Some(&first.history_id), None, Some(&filters))
            .unwrap_err()
            .code,
        "invalid_request"
    );

    let next = session
        .read_history_page(Some(&first.history_id), None)
        .unwrap();
    assert_eq!(next.history_id, first.history_id);
    assert_eq!(next.head_oid, first.head_oid);
    assert!(next.exhausted);
    assert_eq!(next.rows.len(), 1);
    let selected = &next.rows[0];
    assert_eq!(selected.committed_at, 1003);
    assert!(
        first
            .rows
            .iter()
            .chain(&next.rows)
            .map(|row| row.oid.as_str())
            .eq(expected.lines())
    );
    assert!(
        first
            .rows
            .iter()
            .chain(&next.rows)
            .all(|row| row.node_column == 0)
    );
    assert_lanes_connect(first.rows.last().unwrap(), selected);
    assert!(
        selected
            .segments
            .iter()
            .all(|segment| segment.to_edge != RowEdge::Bottom)
    );

    let details = session
        .read_commit_details(&next.history_id, &selected.oid)
        .unwrap();
    assert_eq!(details.base_oid.as_deref(), Some(gap.trim()));
    assert_eq!(details.parent_oids, [gap.trim()]);
    let file = details
        .files
        .iter()
        .find(|file| file.path == other)
        .unwrap();
    let diff = session
        .read_commit_diff(&next.history_id, &selected.oid, &file.file_id)
        .unwrap();
    let documents = diff.documents.unwrap();
    assert_eq!(documents.before, "gap context\n");
    assert_eq!(documents.after, "real selection\n");

    let epoch = HistoryFilters {
        until: Some(0),
        ..HistoryFilters::default()
    };
    let empty = session
        .read_history_page_with_filters(None, None, Some(&epoch))
        .unwrap();
    assert!(empty.rows.is_empty());
    assert!(empty.exhausted);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&repo, &["ls-files", "--stage"]), staged);
    assert_eq!(
        fs::read_to_string(repo.join(other)).unwrap(),
        "worktree content\n"
    );
}

#[test]
fn reads_root_regular_rename_and_first_parent_merge_diffs_without_writes() {
    let fixture = Fixture::new();
    let repo = fixture.repo("commit details", "main");
    let original = ":(glob)*[xy]\n old notes.txt";
    let renamed = "new notes.txt";
    let original_notes = "original notes\nkeep this second line\nkeep this third line\n";
    let updated_notes = "updated notes\nkeep this second line\nkeep this third line\n";
    commit_file(&repo, original, original_notes, "Root commit");
    let root_oid = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    commit_file(&repo, "main.txt", "main content\n", "Main change");
    let main_oid = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();

    git(&repo, &["switch", "--quiet", "-c", "topic", &root_oid]);
    git(&repo, &["mv", "--", original, renamed]);
    fs::write(repo.join(renamed), updated_notes).unwrap();
    git(&repo, &["add", "--", renamed]);
    let args = [
        "commit",
        "--quiet",
        "--author",
        "Fixture Author <author@example.invalid>",
        "-m",
        "Rename notes",
        "-m",
        "First body line.\nSecond body line.",
    ];
    let output = git_command(&repo)
        .args(args)
        .env("GIT_AUTHOR_DATE", "2010-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2020-01-01T00:00:00Z")
        .output()
        .unwrap();
    assert_git_success(&args, &output);
    let topic_oid = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    git(&repo, &["switch", "--quiet", "main"]);
    git(
        &repo,
        &["merge", "--no-ff", "--no-edit", "--quiet", "topic"],
    );
    let merge_oid = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();

    fs::write(repo.join("main.txt"), "staged content\n").unwrap();
    git(&repo, &["add", "--", "main.txt"]);
    fs::write(repo.join("main.txt"), "working content\n").unwrap();
    let before_index = git(&repo, &["diff", "--cached"]);
    let before_worktree = git(&repo, &["hash-object", "--no-filters", "--", "main.txt"]);

    let (session, _) = open("commit details", &repo);
    let history = session.read_history_page(None, None).unwrap();
    let history_id = &history.history_id;
    let topic_row = history
        .rows
        .iter()
        .find(|row| row.oid == topic_oid)
        .unwrap();
    assert_eq!(topic_row.author_name, "Fixture Author");
    assert_eq!(topic_row.committed_at, 1_577_836_800);

    let root = session.read_commit_details(history_id, &root_oid).unwrap();
    assert_eq!(root.worktree_id, history.worktree_id);
    assert_eq!(root.history_id, *history_id);
    assert_eq!(root.oid, root_oid);
    assert_eq!(root.base_oid, None);
    assert!(root.parent_oids.is_empty());
    assert_eq!(root.message, "Root commit\n");
    assert_eq!(root.files.len(), 1);
    let root_file = &root.files[0];
    assert_eq!(root_file.status, 'A');
    assert_eq!(root_file.path, original);
    assert_eq!(root_file.old_path, None);
    let root_patch = session
        .read_commit_diff(history_id, &root_oid, &root_file.file_id)
        .unwrap();
    assert_eq!(root_patch.worktree_id, history.worktree_id);
    assert_eq!(root_patch.history_id, *history_id);
    assert_eq!(root_patch.oid, root_oid);
    assert_eq!(root_patch.file_id, root_file.file_id);
    assert!(root_patch.text.contains("+original notes\n"));
    let root_documents = root_patch.documents.unwrap();
    assert_eq!(root_documents.before, "");
    assert_eq!(root_documents.after, original_notes);

    let ordinary = session.read_commit_details(history_id, &main_oid).unwrap();
    assert_eq!(ordinary.base_oid.as_deref(), Some(root_oid.as_str()));
    assert_eq!(ordinary.files.len(), 1);
    let ordinary_file = &ordinary.files[0];
    assert_eq!(ordinary_file.path, "main.txt");
    assert!(
        session
            .read_commit_diff(history_id, &main_oid, &ordinary_file.file_id)
            .unwrap()
            .text
            .contains("+main content\n")
    );

    let rename = session.read_commit_details(history_id, &topic_oid).unwrap();
    assert_eq!(rename.base_oid.as_deref(), Some(root_oid.as_str()));
    assert_eq!(rename.author_name, topic_row.author_name);
    assert_eq!(rename.committed_at, topic_row.committed_at);
    assert_eq!(
        rename.message,
        "Rename notes\n\nFirst body line.\nSecond body line.\n"
    );
    assert_eq!(rename.files.len(), 1);
    let rename_file = &rename.files[0];
    assert_eq!(rename_file.status, 'R');
    assert_eq!(rename_file.path, renamed);
    assert_eq!(rename_file.old_path.as_deref(), Some(original));
    let rename_patch = session
        .read_commit_diff(history_id, &topic_oid, &rename_file.file_id)
        .unwrap();
    assert!(rename_patch.text.contains("rename from "));
    assert!(rename_patch.text.contains("rename to new notes.txt\n"));
    let rename_documents = rename_patch.documents.as_ref().unwrap();
    assert_eq!(rename_documents.before, original_notes);
    assert_eq!(rename_documents.after, updated_notes);

    let merge = session.read_commit_details(history_id, &merge_oid).unwrap();
    assert_eq!(merge.parent_oids, [main_oid.clone(), topic_oid]);
    assert_eq!(merge.base_oid.as_deref(), Some(main_oid.as_str()));
    assert_eq!(merge.files.len(), 1);
    let merge_file = &merge.files[0];
    assert_eq!(merge_file.path, renamed);
    let merge_patch = session
        .read_commit_diff(history_id, &merge_oid, &merge_file.file_id)
        .unwrap();
    assert_eq!(merge_patch.text, rename_patch.text);
    assert_eq!(merge_patch.documents, rename_patch.documents);
    assert_eq!(
        session
            .read_commit_diff(history_id, &merge_oid, &rename_file.file_id)
            .unwrap_err()
            .code,
        "stale_selection"
    );

    assert_eq!(git(&repo, &["symbolic-ref", "--short", "HEAD"]), "main\n");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]).trim(), merge_oid);
    assert_eq!(git(&repo, &["diff", "--cached"]), before_index);
    assert_eq!(
        git(&repo, &["hash-object", "--no-filters", "--", "main.txt"]),
        before_worktree
    );
}

#[test]
fn historical_rename_diff_excludes_other_changes_under_the_same_path_prefix() {
    let fixture = Fixture::new();
    let repo = fixture.repo("history diff prefix", "main");
    fs::write(repo.join("file"), "regular file\n").unwrap();
    fs::create_dir(repo.join("directory")).unwrap();
    fs::write(repo.join("directory/child"), "nested file\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "Root"]);

    fs::rename(repo.join("file"), repo.join("moving")).unwrap();
    fs::rename(repo.join("directory"), repo.join("file")).unwrap();
    fs::rename(repo.join("moving"), repo.join("directory")).unwrap();
    git(&repo, &["add", "-A"]);

    let (session, _) = open("history diff prefix", &repo);
    let status = session.read_status().unwrap();
    let entry = status
        .files
        .iter()
        .find(|file| file.path == "directory")
        .unwrap();
    let staged = session.read_diff(&entry.id).unwrap();
    assert!(staged.staged_text.contains("+regular file\n"));
    assert!(!staged.staged_text.contains("/child"));

    git(&repo, &["commit", "-qm", "Swap file and directory names"]);
    let history = session.read_history_page(None, None).unwrap();
    let details = session
        .read_commit_details(&history.history_id, &history.head_oid)
        .unwrap();
    assert_eq!(details.files.len(), 2);
    let file = details
        .files
        .iter()
        .find(|file| file.path == "directory")
        .unwrap();
    let diff = session
        .read_commit_diff(&history.history_id, &history.head_oid, &file.file_id)
        .unwrap();
    assert!(diff.text.contains("rename from file\n"));
    assert!(diff.text.contains("rename to directory\n"));
    assert_eq!(diff.text.matches("diff --git ").count(), 1);
    assert!(diff.documents.is_none());
}

fn import_merge_history(repo: &Path) {
    let mut stream = String::new();
    let mut commit = |branch: &str, mark: usize, parents: &[usize]| {
        writeln!(stream, "commit refs/heads/{branch}\nmark :{mark}").unwrap();
        writeln!(
            stream,
            "committer Bushlark Fixture <fixture@example.invalid> {mark} +0000"
        )
        .unwrap();
        writeln!(stream, "data 7\nfixture").unwrap();
        if let Some((parent, merges)) = parents.split_first() {
            writeln!(stream, "from :{parent}").unwrap();
            for parent in merges {
                writeln!(stream, "merge :{parent}").unwrap();
            }
        }
        stream.push('\n');
    };
    commit("main", 1, &[]);
    commit("main", 2, &[1]);
    for mark in 3..=1002 {
        let parent = if mark == 3 { 1 } else { mark - 1 };
        commit("topic", mark, &[parent]);
    }
    commit("main", 1003, &[2, 1002]);
    fast_import(repo, &stream);
}

fn fast_import(repo: &Path, stream: &str) {
    let mut process = git_command(repo)
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    process
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .unwrap();
    let output = process.wait_with_output().unwrap();
    assert_git_success(&["fast-import"], &output);
}

fn assert_lanes_connect(upper: &HistoryRow, lower: &HistoryRow) {
    let out = upper
        .segments
        .iter()
        .filter(|segment| segment.to_edge == RowEdge::Bottom)
        .map(|segment| segment.to_column)
        .collect::<BTreeSet<_>>();
    let incoming = lower
        .segments
        .iter()
        .filter(|segment| segment.from_edge == RowEdge::Top)
        .map(|segment| segment.from_column)
        .collect::<BTreeSet<_>>();
    assert_eq!(out, incoming, "connection after {}", upper.oid);
}

#[test]
fn stages_only_the_selected_hunk_preserving_head_and_worktree() {
    let fixture = Fixture::new();
    let repo = fixture.repo("stage", "main");
    let file = "notes demo.txt";
    prepare_notes(&repo, file);

    let before_head = git(&repo, &["rev-parse", "HEAD"]);
    let before_bytes = git(&repo, &["hash-object", "--no-filters", "--", file]);

    let (session, _) = open("stage", &repo);
    let view = session.read_status().unwrap();
    let entry = &view.files[0];
    assert_eq!((entry.index_status, entry.worktree_status), ('M', 'M'));
    let visible = session.read_diff(&entry.id).unwrap();
    let staged_documents = visible.staged_documents.as_ref().unwrap();
    assert_eq!(
        staged_documents.before,
        git(&repo, &["show", "HEAD:notes demo.txt"])
    );
    assert_eq!(
        staged_documents.after,
        git(&repo, &["show", ":notes demo.txt"])
    );
    let unstaged_documents = visible.unstaged_documents.as_ref().unwrap();
    assert_eq!(unstaged_documents.before, staged_documents.after);
    assert_eq!(
        unstaged_documents.after,
        fs::read_to_string(repo.join(file)).unwrap()
    );
    let selection = visible.selection.unwrap();
    assert_eq!(selection.hunks.len(), 2);
    let wanted = selection
        .hunks
        .iter()
        .find(|hunk| hunk.text.contains("+selected line"))
        .unwrap();
    let result = session
        .stage_hunk(&selection.diff_id, wanted.index)
        .unwrap();
    assert_eq!(result.outcome, StageHunkOutcome::Staged);
    assert!(result.error.is_none());
    let refreshed = result.diff.unwrap();
    assert!(refreshed.staged_text.contains("+already staged line"));
    assert!(refreshed.staged_text.contains("+selected line"));
    assert!(!refreshed.staged_text.contains("+other line"));
    assert_eq!(refreshed.selection.unwrap().hunks.len(), 1);
    assert!(refreshed.unstaged_text.contains("+other line"));
    let refreshed_staged = refreshed.staged_documents.unwrap();
    let refreshed_unstaged = refreshed.unstaged_documents.unwrap();
    assert_eq!(refreshed_staged.before, staged_documents.before);
    assert_eq!(
        refreshed_staged.after,
        git(&repo, &["show", ":notes demo.txt"])
    );
    assert_eq!(refreshed_unstaged.before, refreshed_staged.after);
    assert_eq!(refreshed_unstaged.after, unstaged_documents.after);

    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), before_head);
    assert_eq!(
        git(&repo, &["hash-object", "--no-filters", "--", file]),
        before_bytes
    );
    let staged = git(&repo, &["diff", "--cached", "--", file]);
    assert!(staged.contains("+already staged line"));
    assert!(staged.contains("+selected line"));
    assert!(!staged.contains("+other line"));
    let unstaged = git(&repo, &["diff", "--", file]);
    assert!(unstaged.contains("+other line"));
    assert!(!unstaged.contains("+selected line"));
}

#[test]
fn stages_text_changes_after_a_rename_is_already_in_the_index() {
    let fixture = Fixture::new();
    let repo = fixture.repo("rename", "main");
    git(&repo, &["config", "status.renames", "true"]);
    let old = "original notes.txt";
    let new = "renamed notes.txt";
    prepare_notes(&repo, old);
    git(&repo, &["mv", "--", old, new]);

    let (session, _) = open("rename", &repo);
    let view = session.read_status().unwrap();
    let entry = &view.files[0];
    assert_eq!(entry.path, new);
    assert_eq!((entry.index_status, entry.worktree_status), ('R', 'M'));
    let selection = session.read_diff(&entry.id).unwrap().selection.unwrap();
    let result = session.stage_hunk(&selection.diff_id, 0).unwrap();
    assert_eq!(result.outcome, StageHunkOutcome::Staged);

    let index = git(&repo, &["show", ":renamed notes.txt"]);
    assert!(index.contains("already staged line"));
    assert!(index.contains("selected line"));
    assert!(!index.contains("other line"));
    assert!(git(&repo, &["diff", "--", new]).contains("+other line"));
}

#[test]
fn refreshes_stale_hunk_without_writing_the_index() {
    let fixture = Fixture::new();
    let repo = fixture.repo("stale", "main");
    let file = "notes demo.txt";
    let mut lines = prepare_notes(&repo, file);
    let before_index = git(&repo, &["rev-parse", ":notes demo.txt"]);
    let (session, _) = open("stale", &repo);
    let view = session.read_status().unwrap();
    let initial = session
        .read_diff(&view.files[0].id)
        .unwrap()
        .selection
        .unwrap();

    lines[19] = "external edit".into();
    write_notes(&repo, file, &lines);
    let result = session.stage_hunk(&initial.diff_id, 0).unwrap();
    assert_eq!(result.outcome, StageHunkOutcome::StaleDiff);
    assert_eq!(git(&repo, &["rev-parse", ":notes demo.txt"]), before_index);
    let refreshed = result.diff.unwrap();
    let documents = refreshed.unstaged_documents.unwrap();
    assert_eq!(
        documents.after,
        fs::read_to_string(repo.join(file)).unwrap()
    );
    let selection = refreshed.selection.unwrap();
    assert_ne!(selection.diff_id, initial.diff_id);
    assert!(selection.hunks[0].text.contains("+external edit"));
}

#[test]
fn treats_git_pathspec_metacharacters_and_newlines_as_filename_bytes() {
    let fixture = Fixture::new();
    let repo = fixture.repo("path", "main");
    let file = ":(glob)*[xy]\n.txt";
    prepare_notes(&repo, file);
    let (session, _) = open("literal path", &repo);
    let view = session.read_status().unwrap();
    assert_eq!(view.files[0].path, file);
    let selection = session
        .read_diff(&view.files[0].id)
        .unwrap()
        .selection
        .unwrap();
    assert_eq!(
        session.stage_hunk(&selection.diff_id, 0).unwrap().outcome,
        StageHunkOutcome::Staged
    );
    assert!(git(&repo, &["diff", "--cached", "--", file]).contains("+selected line"));
}

#[test]
fn keeps_exact_text_boundaries_and_falls_back_for_binary_diffs() {
    let fixture = Fixture::new();
    let repo = fixture.repo("document types", "main");
    git(&repo, &["config", "diff.suppressBlankEmpty", "true"]);
    let before = "first\n\nold tail";
    let after = "first\n\nnew tail";
    fs::write(repo.join("notes.txt"), before).unwrap();
    fs::write(repo.join("data.bin"), b"\0old").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "Root"]);

    fs::write(repo.join("notes.txt"), after).unwrap();
    fs::write(repo.join("data.bin"), b"\0new").unwrap();
    let (session, _) = open("document types", &repo);
    let state = session.read_status().unwrap();
    let notes = state
        .files
        .iter()
        .find(|file| file.path == "notes.txt")
        .unwrap();
    let diff = session.read_diff(&notes.id).unwrap();
    let documents = diff.unstaged_documents.unwrap();
    assert_eq!(documents.before, before);
    assert_eq!(documents.after, after);
    assert_eq!(diff.selection.unwrap().hunks.len(), 1);

    fs::write(repo.join("notes.txt"), "").unwrap();
    let empty = session
        .read_diff(&notes.id)
        .unwrap()
        .unstaged_documents
        .unwrap();
    assert_eq!(empty.before, before);
    assert_eq!(empty.after, "");

    let binary = state
        .files
        .iter()
        .find(|file| file.path == "data.bin")
        .unwrap();
    let diff = session.read_diff(&binary.id).unwrap();
    assert!(diff.unstaged_documents.is_none());
    assert!(diff.selection.is_none());
    assert!(!diff.unstaged_text.is_empty());
}

fn prepare_notes(repo: &Path, file: &str) -> Vec<String> {
    let mut lines = (1..=48)
        .map(|line| format!("line {line}"))
        .collect::<Vec<_>>();
    write_notes(repo, file, &lines);
    git(repo, &["add", "--", file]);
    git(repo, &["commit", "-qm", "root"]);
    lines[3] = "already staged line".into();
    write_notes(repo, file, &lines);
    git(repo, &["add", "--", file]);
    lines[19] = "selected line".into();
    lines[39] = "other line".into();
    write_notes(repo, file, &lines);
    lines
}

fn write_notes(repo: &Path, file: &str, lines: &[String]) {
    fs::write(repo.join(file), format!("{}\n", lines.join("\n"))).unwrap();
}

#[test]
fn continues_rebase_after_reopening_the_linked_worktree() {
    let fixture = Fixture::new();
    let (upstream, topic, _) = prepare_linked_rebase(&fixture);
    let (upstream_session, _) = open("upstream", &upstream);
    assert_eq!(
        upstream_session.read_status().unwrap().rebase,
        RebaseState::Idle
    );
    show_conflict_and_close(&topic);
    let (reopened, _) = open("topic reopened", &topic);
    assert!(matches!(
        reopened.read_status().unwrap().rebase,
        RebaseState::Conflicted { .. }
    ));

    fs::write(topic.join("conflict.txt"), "resolved\n").unwrap();
    git(&topic, &["add", "--", "conflict.txt"]);
    assert_eq!(
        reopened.read_status().unwrap().rebase,
        RebaseState::CanContinue
    );
    let result = reopened.rebase_action(RebaseAction::Continue).unwrap();
    assert_eq!(
        result.outcome,
        RebaseActionOutcome::Completed,
        "{:?}",
        result.error
    );
    assert_rebase_ended(&topic, result.snapshot.rebase);
    git(&topic, &["merge-base", "--is-ancestor", "upstream", "HEAD"]);
    assert_eq!(
        git(&topic, &["rev-list", "--count", "upstream..HEAD"]),
        "2\n"
    );
    assert_eq!(git(&topic, &["show", "HEAD:conflict.txt"]), "resolved\n");
    assert_eq!(git(&topic, &["show", "HEAD:later.txt"]), "later\n");
}

#[test]
fn aborts_rebase_after_reopening_the_linked_worktree() {
    let fixture = Fixture::new();
    let (_, topic, original_head) = prepare_linked_rebase(&fixture);
    show_conflict_and_close(&topic);

    let (reopened, _) = open("topic reopened", &topic);
    let result = reopened.rebase_action(RebaseAction::Abort).unwrap();
    assert_eq!(
        result.outcome,
        RebaseActionOutcome::Completed,
        "{:?}",
        result.error
    );
    assert_rebase_ended(&topic, result.snapshot.rebase);
    assert_eq!(git(&topic, &["rev-parse", "HEAD"]), original_head);
    assert_eq!(
        fs::read_to_string(topic.join("conflict.txt")).unwrap(),
        "topic\n"
    );
    assert_eq!(
        fs::read_to_string(topic.join("later.txt")).unwrap(),
        "later\n"
    );
}

fn prepare_linked_rebase(fixture: &Fixture) -> (PathBuf, PathBuf, String) {
    let upstream = fixture.repo("upstream", "upstream");
    commit_file(&upstream, "conflict.txt", "original\n", "common base");
    let topic = fixture.0.join("topic");
    git(
        &upstream,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "topic",
            topic.to_str().unwrap(),
        ],
    );
    commit_file(&upstream, "conflict.txt", "upstream\n", "upstream change");
    commit_file(&topic, "conflict.txt", "topic\n", "topic change");
    commit_file(&topic, "later.txt", "later\n", "later topic commit");
    let original_head = git(&topic, &["rev-parse", "HEAD"]);
    let output = git_command(&topic)
        .args(["rebase", "--interactive", "upstream"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    (upstream, topic, original_head)
}

fn commit_file(repo: &Path, file: &str, contents: &str, message: &str) {
    fs::write(repo.join(file), contents).unwrap();
    git(repo, &["add", "--", file]);
    git(repo, &["commit", "-qm", message]);
}

fn show_conflict_and_close(topic: &Path) {
    let (session, summary) = open("topic", topic);
    assert!(matches!(summary.head, HeadState::Detached { .. }));
    let view = session.read_status().unwrap();
    let conflicted = &view.files[0];
    assert!(conflicted.unmerged);
    assert_eq!(conflicted.path, "conflict.txt");
    assert_eq!(
        view.rebase,
        RebaseState::Conflicted {
            file_ids: vec![conflicted.id.clone()]
        }
    );
    assert_eq!(
        session
            .rebase_action(RebaseAction::Continue)
            .unwrap_err()
            .code,
        "action_unavailable"
    );
    session.close();
}

fn assert_rebase_ended(topic: &Path, state: RebaseState) {
    assert_eq!(state, RebaseState::Idle);
    assert_eq!(git(topic, &["symbolic-ref", "--short", "HEAD"]), "topic\n");
    let state_path = git(
        topic,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "rebase-merge",
        ],
    );
    assert!(!Path::new(state_path.trim()).exists());
    assert!(git(topic, &["status", "--porcelain=v2"]).is_empty());
}

#[path = "operations/record.rs"]
mod record;

#[path = "operations/repository.rs"]
mod repository_operations;

#[path = "operations/integration.rs"]
mod integration;

#[path = "operations/inspection.rs"]
mod inspection;

#[path = "operations/shelf.rs"]
mod shelf;

#[path = "operations/discovery.rs"]
mod discovery;
