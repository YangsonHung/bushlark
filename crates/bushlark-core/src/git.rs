use std::ffi::{OsStr, OsString};
use std::io::{self, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Output, Stdio};
use std::sync::{Arc, Mutex};

use serde::Serialize;

const GIT: &str = "/usr/bin/git";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObjectView {
    Repository,
    Original,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_exit_code: Option<i32>,
}

impl CommandError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            git_exit_code: None,
        }
    }

    pub(crate) fn from_git(code: &'static str, message: &str, output: &Output) -> Self {
        let detail = String::from_utf8_lossy(&output.stderr);
        let detail = detail.trim();
        Self {
            code,
            message: if detail.is_empty() {
                message.to_owned()
            } else {
                format!("{message}\n{detail}")
            },
            git_exit_code: output.status.code(),
        }
    }
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for CommandError {}

pub struct GitRequest<'a> {
    pub root: Option<&'a Path>,
    pub args: &'a [&'a OsStr],
    pub input: Option<&'a [u8]>,
    pub editor: Option<&'a OsStr>,
}

pub trait GitRunner: Send + Sync {
    fn run(&self, request: GitRequest<'_>) -> Result<Output, CommandError>;
    fn run_with_sequence_editor(
        &self,
        _request: GitRequest<'_>,
        _editor: &OsStr,
    ) -> Result<Output, CommandError> {
        Err(CommandError::new(
            "action_unavailable",
            "此 Git 执行器不支持交互式变基。",
        ))
    }

    fn run_with_index(
        &self,
        _request: GitRequest<'_>,
        _index: &Path,
    ) -> Result<Output, CommandError> {
        Err(CommandError::new(
            "action_unavailable",
            "当前 Git 执行器不支持临时索引。",
        ))
    }
    fn run_with_author(
        &self,
        _request: GitRequest<'_>,
        _name: &str,
        _email: &str,
        _date: &str,
    ) -> Result<Output, CommandError> {
        Err(CommandError::new(
            "action_unavailable",
            "当前 Git 执行器不支持保留原提交作者。",
        ))
    }
    fn start_history(&self, request: GitRequest<'_>) -> Result<HistoryProcess, CommandError>;
}

#[derive(Default)]
pub struct SystemGit;

impl SystemGit {
    fn command(request: &GitRequest<'_>) -> Command {
        let mut command = Command::new(GIT);
        command.arg("--no-pager");
        if let Some(root) = request.root {
            command.arg("-C").arg(root);
        }

        // A Git environment inherited from a shell or hook must not redirect the selected worktree.
        for variable in [
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
            "GIT_COMMON_DIR",
            "GIT_DIR",
            "GIT_INDEX_FILE",
            "GIT_NAMESPACE",
            "GIT_OBJECT_DIRECTORY",
            "GIT_PREFIX",
            "GIT_SHALLOW_FILE",
            "GIT_WORK_TREE",
        ] {
            command.env_remove(variable);
        }
        if let Some(editor) = request.editor {
            command.env("GIT_EDITOR", editor);
        }
        let verb = request.args.first().and_then(|s| s.to_str());
        if verb == Some("status") {
            command.env("GIT_OPTIONAL_LOCKS", "0");
        }
        if matches!(verb, Some("clone" | "submodule")) {
            command.args(["-c", "core.hooksPath=/dev/null"]);
        }
        if verb == Some("submodule") && request.args.get(1) == Some(&OsStr::new("add")) {
            // The destination is a directory name, then a pathspec in Git's
            // internal add. A literal '*' must not stage its siblings.
            command.arg("--literal-pathspecs");
        }
        if matches!(
            verb,
            Some("clone" | "fetch" | "pull" | "push" | "submodule")
        ) {
            command
                .env("GIT_ALLOW_PROTOCOL", "file:git:http:https:ssh")
                .env("GIT_TERMINAL_PROMPT", "0")
                .args(["-c", "credential.interactive=false"]);
        }
        command.args(request.args);
        command
    }

    fn execute(mut command: Command, input: Option<&[u8]>) -> Result<Output, CommandError> {
        let Some(input) = input else {
            return command.output().map_err(spawn_failed);
        };

        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(spawn_failed)?;
        let mut stdin = child.stdin.take().expect("Git stdin is piped");

        // Git may emit an error before reading the full patch.
        std::thread::scope(|scope| {
            let writer = scope.spawn(move || stdin.write_all(input));
            let output = child.wait_with_output().map_err(io_failed)?;
            let write_result = writer.join().expect("Git stdin writer does not panic");
            if output.status.success() {
                write_result.map_err(io_failed)?;
            }
            Ok(output)
        })
    }
}

impl GitRunner for SystemGit {
    fn run(&self, request: GitRequest<'_>) -> Result<Output, CommandError> {
        Self::execute(Self::command(&request), request.input)
    }

    fn run_with_sequence_editor(
        &self,
        request: GitRequest<'_>,
        editor: &OsStr,
    ) -> Result<Output, CommandError> {
        let mut command = Self::command(&request);
        command.env("GIT_SEQUENCE_EDITOR", editor);
        Self::execute(command, request.input)
    }

    fn run_with_index(
        &self,
        request: GitRequest<'_>,
        index: &Path,
    ) -> Result<Output, CommandError> {
        let mut command = Self::command(&request);
        command.env("GIT_INDEX_FILE", index);
        Self::execute(command, request.input)
    }

    fn run_with_author(
        &self,
        request: GitRequest<'_>,
        name: &str,
        email: &str,
        date: &str,
    ) -> Result<Output, CommandError> {
        let mut command = Self::command(&request);
        command
            .env("GIT_AUTHOR_NAME", name)
            .env("GIT_AUTHOR_EMAIL", email)
            .env("GIT_AUTHOR_DATE", date);
        Self::execute(command, request.input)
    }

    fn start_history(&self, request: GitRequest<'_>) -> Result<HistoryProcess, CommandError> {
        let mut child = Self::command(&request)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(spawn_failed)?;
        let stdout = child.stdout.take().expect("Git history stdout is piped");
        Ok(HistoryProcess {
            stdout,
            control: Arc::new(HistoryControl(Mutex::new(Some(child)))),
        })
    }
}

pub struct HistoryProcess {
    pub(crate) stdout: ChildStdout,
    pub(crate) control: Arc<HistoryControl>,
}

pub(crate) struct HistoryControl(Mutex<Option<Child>>);

impl HistoryControl {
    pub(crate) fn finish(&self) -> Result<(), CommandError> {
        let child = self.0.lock().expect("history process lock poisoned").take();
        if let Some(mut child) = child {
            let exit = child.wait().map_err(io_failed)?;
            if !exit.success() {
                return Err(CommandError {
                    code: "git_failed",
                    message: "Git 读取提交历史失败。".into(),
                    git_exit_code: exit.code(),
                });
            }
        }
        Ok(())
    }

    pub(crate) fn cancel(&self) {
        let child = self.0.lock().expect("history process lock poisoned").take();
        if let Some(mut child) = child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for HistoryControl {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn spawn_failed(error: io::Error) -> CommandError {
    if error.kind() == io::ErrorKind::NotFound || error.kind() == io::ErrorKind::PermissionDenied {
        CommandError::new("git_unavailable", format!("无法运行系统 Git：{error}"))
    } else {
        io_failed(error)
    }
}

pub(crate) fn io_failed(error: io::Error) -> CommandError {
    CommandError::new("git_failed", format!("与 Git 交换数据失败：{error}"))
}

pub(crate) fn run(
    git: &dyn GitRunner,
    root: Option<&Path>,
    args: &[&str],
) -> Result<Output, CommandError> {
    let args = args.iter().map(OsStr::new).collect::<Vec<_>>();
    git.run(GitRequest {
        root,
        args: &args,
        input: None,
        editor: None,
    })
}

pub(crate) fn line(bytes: &[u8]) -> &[u8] {
    bytes.strip_suffix(b"\n").unwrap_or(bytes)
}

pub(crate) fn exact_pathspec(path: &OsStr) -> OsString {
    let mut spec = b":(top,glob)".to_vec();
    let bytes = path.as_bytes();
    for (index, byte) in bytes.iter().copied().enumerate() {
        // Escape the final byte so Git uses the glob matcher for an exact match.
        if index + 1 == bytes.len() || matches!(byte, b'\\' | b'*' | b'?' | b'[' | b']') {
            spec.push(b'\\');
        }
        spec.push(byte);
    }
    OsString::from_vec(spec)
}
