use crate::git::run;
use crate::{CommandError, GitRunner, WorktreeSession};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitIdentity {
    pub name: String,
    pub email: String,
    pub signing_key: String,
    pub signing_format: String,
    pub sign_commits: Option<bool>,
}

impl GitIdentity {
    fn fields(&self) -> [(&'static str, &str); 5] {
        let sign = match self.sign_commits {
            None => "",
            Some(true) => "true",
            Some(false) => "false",
        };
        [
            ("user.name", &self.name),
            ("user.email", &self.email),
            ("gpg.format", &self.signing_format),
            ("user.signingKey", &self.signing_key),
            ("commit.gpgSign", sign),
        ]
    }

    fn validate(&self) -> Result<(), CommandError> {
        if self
            .fields()
            .iter()
            .any(|(_, value)| value.contains(['\r', '\n', '\0']))
            || self.name.contains(['<', '>'])
            || self.email.contains(['<', '>'])
        {
            return Err(CommandError::new(
                "invalid_request",
                "请分别填写单行姓名、邮箱与签名密钥标识。",
            ));
        }
        if self.signing_key.contains("PRIVATE KEY") {
            return Err(CommandError::new(
                "invalid_request",
                "请填写密钥 ID 或公钥路径，请勿粘贴私钥。",
            ));
        }
        if !matches!(
            self.signing_format.as_str(),
            "" | "openpgp" | "ssh" | "x509"
        ) {
            return Err(CommandError::new(
                "invalid_request",
                "无法识别当前签名格式。",
            ));
        }
        Ok(())
    }
}

// Resolve in the queried worktree so includes, per-repository identities and
// Git's author environment all agree with the next commit.
pub(crate) fn author_pattern(
    git: &dyn GitRunner,
    root: &std::path::Path,
    regex: bool,
) -> Result<String, CommandError> {
    let output = run(git, Some(root), &["var", "GIT_AUTHOR_IDENT"])?;
    let missing = || CommandError::new("missing_author", "请先配置当前仓库的 Git 作者身份。");
    if !output.status.success() {
        return Err(missing());
    }
    let ident = String::from_utf8_lossy(&output.stdout);
    let (_, rest) = ident.rsplit_once('<').ok_or_else(missing)?;
    let (email, _) = rest
        .split_once('>')
        .filter(|(email, _)| !email.is_empty())
        .ok_or_else(missing)?;
    // Git applies the message's regular-expression mode to --author too.
    let mut pattern = String::from("<");
    for ch in email.chars() {
        if regex && r"\.^$|?*+()[]{}".contains(ch) {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push('>');
    Ok(pattern)
}

impl WorktreeSession {
    pub fn repository_identity(&self) -> Result<GitIdentity, CommandError> {
        self.ensure_open()?;
        let read = |key: &str| {
            let mut args = vec!["config", "--local", "--no-includes", "--null", "--get-all"];
            if key == "commit.gpgSign" {
                args.push("--bool");
            }
            args.push(key);
            let output = run(self.git.as_ref(), Some(&self.root), &args)?;
            if output.status.code() == Some(1) && output.stderr.is_empty() {
                return Ok(String::new());
            }
            if !output.status.success() {
                return Err(CommandError::new(
                    "git_failed",
                    format!("无法读取本仓库的 {key}。"),
                ));
            }
            let value = output
                .stdout
                .strip_suffix(&[0])
                .ok_or_else(|| CommandError::new("git_failed", "Git 配置不完整。"))?;
            let value = std::str::from_utf8(value)
                .map_err(|_| CommandError::new("invalid_encoding", "Git 配置不是 UTF-8。"))?;
            if value.contains('\0') {
                return Err(CommandError::new(
                    "action_unavailable",
                    format!("{key} 有多个值，请先在 Git 中检查。"),
                ));
            }
            Ok(value.to_owned())
        };
        let identity = GitIdentity {
            name: read("user.name")?,
            email: read("user.email")?,
            signing_key: read("user.signingKey")?,
            signing_format: read("gpg.format")?,
            sign_commits: match read("commit.gpgSign")?.as_str() {
                "" => None,
                "true" => Some(true),
                "false" => Some(false),
                _ => return Err(CommandError::new("git_failed", "无法读取提交签名开关。")),
            },
        };
        identity.validate()?;
        Ok(identity)
    }

    pub fn save_repository_identity(
        &self,
        expected: &GitIdentity,
        identity: &GitIdentity,
    ) -> Result<(), CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        identity.validate()?;
        if &self.repository_identity()? != expected {
            return Err(CommandError::new(
                "stale_selection",
                "仓库身份配置已变化，请重新打开设置。",
            ));
        }
        let mut written = Vec::new();
        for ((key, old), (_, value)) in expected.fields().into_iter().zip(identity.fields()) {
            if old == value {
                continue;
            }
            self.ensure_open()?;
            let mut args = vec!["config", "--local", "--no-includes"];
            if value.is_empty() {
                args.extend(["--unset", "--", key]);
            } else {
                args.extend(["--", key, value]);
            }
            if !run(self.git.as_ref(), Some(&self.root), &args)?
                .status
                .success()
            {
                let mut message = format!("无法保存本仓库的 {key}。");
                if !written.is_empty() {
                    message.push_str(&format!("已保存 {}。", written.join("、")));
                }
                return Err(CommandError::new("git_failed", message));
            }
            written.push(key);
        }
        Ok(())
    }
}
