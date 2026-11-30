use bushlark_core::CommandError;
use serde::Serialize;

pub struct Operation {
    action: &'static str,
    trace_id: String,
    pub resource_id: Option<String>,
}

impl Operation {
    pub fn new(action: &'static str, trace_id: String, resource_id: Option<String>) -> Self {
        Self {
            action,
            trace_id,
            resource_id,
        }
    }

    pub fn validate(&self) -> Result<(), CommandError> {
        if self.trace_id.is_empty()
            || self.trace_id.len() > 64
            || !self
                .trace_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(CommandError::new("invalid_request", "请求标识无效"));
        }
        Ok(())
    }

    pub fn report<T: Serialize, F: Serialize>(
        &self,
        event: &'static str,
        result: T,
        fields: F,
        error: Option<&CommandError>,
    ) {
        let resource_id = self.resource_id.as_deref().filter(|id| {
            id.strip_prefix("worktree-").is_some_and(|number| {
                !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
            })
        });
        let diagnostic = Diagnostic {
            level: if error.is_some() { "ERROR" } else { "INFO" },
            event,
            trace_id: &self.trace_id,
            resource_id,
            action: self.action,
            result,
            error_code: error.map(|error| error.code.as_ref()),
            git_exit_code: error.and_then(|error| error.git_exit_code),
            fields,
        };
        if let Ok(line) = serde_json::to_string(&diagnostic) {
            if error.is_some() {
                eprintln!("{line}");
            } else {
                println!("{line}");
            }
        }
    }
}

#[derive(Serialize)]
struct Diagnostic<'a, T, F> {
    level: &'static str,
    event: &'static str,
    trace_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    resource_id: Option<&'a str>,
    action: &'static str,
    result: T,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    git_exit_code: Option<i32>,
    #[serde(flatten)]
    fields: F,
}
