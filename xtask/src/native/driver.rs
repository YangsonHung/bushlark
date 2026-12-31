use std::{
    io::{self, BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

#[derive(Deserialize)]
pub(super) struct Reply {
    ok: bool,
    error: Option<String>,
    #[serde(default)]
    pub count: usize,
    #[serde(default)]
    pub windows: Vec<Window>,
    #[serde(default)]
    pub elements: Vec<Element>,
}

#[derive(Deserialize)]
pub(super) struct Window {
    pub id: u64,
    pub title: String,
    pub visible: bool,
    pub width: f64,
    pub height: f64,
}

#[derive(Deserialize)]
pub(super) struct Element {
    pub label: Value,
    pub value: Value,
    pub visible: bool,
    #[serde(deserialize_with = "flag")]
    pub disabled: bool,
    #[serde(deserialize_with = "flag")]
    pub focused: bool,
    #[serde(default)]
    pub selected: bool,
    #[serde(default)]
    pub checked: Option<bool>,
    pub bounds: Bounds,
}

fn flag<'de, D: Deserializer<'de>>(de: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(de)?.unwrap_or(false))
}

#[derive(Deserialize)]
pub(super) struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub(super) struct Driver {
    child: Child,
    replies: Receiver<io::Result<String>>,
    deadline: Instant,
    pub main: u64,
}

impl Driver {
    pub fn start(mut cmd: Command, count: usize) -> Result<Self> {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("Start Bushlark with the GPUI Kit driver")?;
        let stdout = child.stdout.take().unwrap();
        let (tx, replies) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut app = Self {
            child,
            replies,
            deadline: Instant::now() + Duration::from_secs(60),
            main: 0,
        };
        let reply = app.until("windows", |r| Ok(r.windows.len() == count))?;
        ensure!(
            reply.windows.iter().all(|w| !w.visible),
            "Test windows must be hidden"
        );
        app.main = reply.windows[0].id;
        Ok(app)
    }

    pub fn command(&mut self, step: impl AsRef<str>) -> Result<Reply> {
        let step = step.as_ref();
        let input = self.child.stdin.as_mut().unwrap();
        writeln!(input, "{step}").with_context(|| format!("Send {step}"))?;
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        let line = self
            .replies
            .recv_timeout(remaining)
            .with_context(|| format!("Waiting for Bushlark during {step}"))??;
        let reply: Reply = serde_json::from_str(&line)
            .with_context(|| format!("Invalid reply to {step}: {line}"))?;
        ensure!(
            reply.ok,
            "{step} failed: {}",
            reply.error.as_deref().unwrap_or("driver error")
        );
        Ok(reply)
    }

    pub fn until(
        &mut self,
        step: impl AsRef<str>,
        mut matches: impl FnMut(&Reply) -> Result<bool>,
    ) -> Result<Reply> {
        let step = step.as_ref();
        for _ in 0..75 {
            let reply = self.command(step)?;
            if matches(&reply)? {
                return Ok(reply);
            }
            self.command("wait 100")?;
        }
        bail!("Timed out on {step}");
    }

    pub fn ready(&mut self, id: &str) -> Result<Element> {
        self.ready_label(id, "")
    }

    pub fn ready_label(&mut self, id: &str, label: &str) -> Result<Element> {
        let matches =
            |el: &Element| el.visible && !el.disabled && (label.is_empty() || el.label == label);
        let reply = self.until(format!("find id:{id}"), |r| {
            Ok(r.elements.iter().any(matches))
        })?;
        Ok(reply.elements.into_iter().find(matches).unwrap())
    }

    pub fn absent(&mut self, id: &str) -> Result<()> {
        self.until(format!("find id:{id}"), |r| Ok(r.count == 0))?;
        Ok(())
    }

    pub fn click(&mut self, id: &str) -> Result<()> {
        self.click_with(id, "")
    }

    pub fn click_with(&mut self, id: &str, options: &str) -> Result<()> {
        self.ready(id)?;
        self.command(format!("click id:{id} {options}"))?;
        Ok(())
    }

    pub fn target(&mut self, id: u64) -> Result<()> {
        self.command(format!("target {id}"))?;
        Ok(())
    }

    pub fn switch_project(&mut self, path: &Path) -> Result<u64> {
        let name = path.file_name().unwrap().to_string_lossy();
        let title = format!("{name} — Bushlark");
        let reply = self.until("windows", |r| {
            Ok(r.windows.iter().any(|w| w.title == title))
        })?;
        let id = reply.windows.iter().find(|w| w.title == title).unwrap().id;
        self.click("project-switcher")?;
        let item = format!("project-window-{id}");
        self.ready_label(&item, &name)?;
        self.click(&item)?;
        self.absent("projects-menu")?;
        self.target(id)?;
        Ok(id)
    }

    pub fn finish(mut self) -> Result<()> {
        self.child.stdin.take();
        crate::wait_until(&mut self.child, self.deadline)
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
