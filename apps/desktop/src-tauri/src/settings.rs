use crate::dto::{IntoFolder, Overwrite};
use ac_engine::ArchiveError;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};
use tauri::ipc::{InvokeResponseBody, IpcResponse};

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    BesideArchive,
    Custom,
}
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    System,
    Light,
    Dark,
}
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum Language {
    #[serde(rename = "zh-CN")]
    Chinese,
    #[serde(rename = "en")]
    English,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub extract_target: Target,
    pub custom_dir: String,
    pub into_folder: IntoFolder,
    pub overwrite: Overwrite,
    pub open_folder_after: bool,
    pub theme: Theme,
    pub language: Language,
    pub shell_menu: bool,
    pub auto_close_mini: bool,
    pub recent: Vec<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            extract_target: Target::BesideArchive,
            custom_dir: String::new(),
            into_folder: IntoFolder::Auto,
            overwrite: Overwrite::Rename,
            open_folder_after: false,
            theme: Theme::System,
            language: Language::Chinese,
            shell_menu: false,
            auto_close_mini: true,
            recent: vec![],
        }
    }
}

pub fn load(path: &Path) -> Result<Settings, ArchiveError> {
    let data = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(e) => return Err(e.into()),
    };
    let mut settings: Settings = InvokeResponseBody::Json(data)
        .deserialize()
        .map_err(|err| ArchiveError::Io(format!("settings.json: {err}")))?;
    settings.recent.truncate(8);
    Ok(settings)
}

pub fn save(path: &Path, settings: &Settings) -> Result<(), ArchiveError> {
    let InvokeResponseBody::Json(data) = settings
        .body()
        .map_err(|e| ArchiveError::Internal(e.to_string()))?
    else {
        return Err(ArchiveError::Internal("expected JSON settings".into()));
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(data.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result.map_err(Into::into)
}
