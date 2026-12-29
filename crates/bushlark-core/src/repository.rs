use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::git::{CommandError, GitRequest, GitRunner};

pub fn initialize_repository(git: &dyn GitRunner, destination: &Path) -> Result<(), CommandError> {
    validate_destination(destination)?;
    let output = git.run(GitRequest {
        root: None,
        args: &[
            OsStr::new("init"),
            OsStr::new("--initial-branch=main"),
            OsStr::new("--"),
            destination.as_os_str(),
        ],
        input: None,
        editor: None,
    })?;
    if !output.status.success() {
        return Err(CommandError::from_git(
            "git_failed",
            "Git 初始化仓库失败。",
            &output,
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CloneOptions {
    pub depth: Option<u32>,
    pub recursive: bool,
}

pub fn clone_repository(
    git: &dyn GitRunner,
    url: &str,
    destination: &Path,
) -> Result<(), CommandError> {
    clone_with_options(git, url, destination, CloneOptions::default())
}

pub fn clone_with_options(
    git: &dyn GitRunner,
    url: &str,
    destination: &Path,
    options: CloneOptions,
) -> Result<(), CommandError> {
    let url = url.trim();
    if url.is_empty() || url.contains('\0') {
        return Err(CommandError::new(
            "invalid_request",
            "请输入有效的仓库地址。",
        ));
    }
    if options.depth == Some(0) {
        return Err(CommandError::new("invalid_request", "克隆深度必须大于零。"));
    }
    validate_destination(destination)?;
    let recurse = if options.recursive {
        "--recurse-submodules"
    } else {
        "--no-recurse-submodules"
    };
    let mut args = vec![OsStr::new("clone"), OsStr::new(recurse)];
    let depth;
    if let Some(count) = options.depth {
        depth = format!("--depth={count}");
        args.extend([OsStr::new("--no-local"), OsStr::new(&depth)]);
    }
    args.extend([OsStr::new("--"), OsStr::new(url), destination.as_os_str()]);
    let output = git.run(GitRequest {
        root: None,
        args: &args,
        input: None,
        editor: None,
    })?;
    if !output.status.success() {
        // Git stderr can contain the source URL, including embedded credentials.
        return Err(CommandError {
            code: "git_failed",
            message: "克隆仓库失败，请检查地址、访问权限或网络连接。".into(),
            git_exit_code: output.status.code(),
        });
    }
    Ok(())
}

fn validate_destination(destination: &Path) -> Result<(), CommandError> {
    if !destination.is_absolute() || destination.file_name().is_none() {
        return Err(CommandError::new(
            "invalid_request",
            "请选择仓库目录的绝对路径。",
        ));
    }
    if !destination.parent().is_some_and(Path::is_dir) {
        return Err(CommandError::new(
            "invalid_request",
            "仓库的上级目录不存在。",
        ));
    }
    match fs::symlink_metadata(destination) {
        Ok(metadata) if metadata.is_dir() => {
            let mut entries = fs::read_dir(destination).map_err(destination_read_error)?;
            if entries
                .next()
                .transpose()
                .map_err(destination_read_error)?
                .is_some()
            {
                return Err(CommandError::new(
                    "invalid_request",
                    "仓库目标目录必须为空。",
                ));
            }
            Ok(())
        }
        Ok(_) => Err(CommandError::new(
            "invalid_request",
            "仓库目标路径已被占用。",
        )),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(destination_read_error(error)),
    }
}

fn destination_read_error(error: std::io::Error) -> CommandError {
    CommandError::new("git_failed", format!("无法检查仓库目标路径：{error}"))
}
