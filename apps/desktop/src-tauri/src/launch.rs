use serde::Serialize;
use std::{
    path::Path,
    time::{Duration, Instant},
};

#[derive(Clone, Serialize)]
pub struct Launch {
    pub action: String,
    pub paths: Vec<String>,
}

impl Launch {
    pub fn quick(&self) -> bool {
        matches!(
            self.action.as_str(),
            "extract-here" | "extract-folder" | "compress-quick" | "compress-quick-7z"
        )
    }
}

pub fn parse(args: &[String], cwd: &Path) -> Option<Launch> {
    let (action, paths) = match args.first()?.as_str() {
        "--open"
        | "--extract-dialog"
        | "--extract-here"
        | "--extract-folder"
        | "--compress-quick"
        | "--compress-quick-7z"
        | "--compress-dialog" => (&args[0][2..], &args[1..]),
        arg if !arg.starts_with('-') => ("open", args),
        _ => return None,
    };
    if paths.is_empty() {
        return None;
    }
    Some(Launch {
        action: action.into(),
        paths: paths
            .iter()
            .map(|p| cwd.join(p).display().to_string())
            .collect(),
    })
}

#[derive(Default)]
pub struct LaunchQueue {
    pending: Vec<Launch>,
    last: Option<Instant>,
}
impl LaunchQueue {
    pub fn push(&mut self, launch: Launch, now: Instant) {
        let within = self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) <= Duration::from_millis(400));
        self.last = Some(now);
        if let Some(prev) = self.pending.last_mut() {
            if within && launch.action.starts_with("compress-") && launch.action == prev.action {
                prev.paths.extend(launch.paths);
                return;
            }
        }
        self.pending.push(launch);
    }
    pub fn take(&mut self) -> Vec<Launch> {
        std::mem::take(&mut self.pending)
    }
}
