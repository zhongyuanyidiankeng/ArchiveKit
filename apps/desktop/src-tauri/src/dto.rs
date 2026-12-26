use ac_engine::ArchiveError;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Debug)]
pub struct Failure {
    pub code: &'static str,
    pub message: String,
}
impl From<ArchiveError> for Failure {
    fn from(err: ArchiveError) -> Self {
        Self {
            code: err.code(),
            message: err.to_string(),
        }
    }
}
pub type Reply<T> = Result<T, Failure>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryDto {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub packed_size: Option<u64>,
    pub mtime: Option<i64>,
    pub encrypted: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveInfo {
    pub path: PathBuf,
    pub format: &'static str,
    pub size_on_disk: u64,
    pub entry_count: usize,
    pub total_size: u64,
    pub encrypted: bool,
    pub entries: Vec<EntryDto>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Overwrite {
    Rename,
    Skip,
    #[serde(rename = "overwrite")]
    Replace,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IntoFolder {
    Auto,
    Always,
    Never,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Fast,
    Normal,
    Max,
}
#[derive(Deserialize)]
pub enum WriteFormat {
    #[serde(rename = "zip")]
    Zip,
    #[serde(rename = "7z")]
    SevenZ,
    #[serde(rename = "tar.gz")]
    TarGz,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractArgs {
    pub archive_path: PathBuf,
    pub dest_dir: PathBuf,
    pub entries: Option<Vec<String>>,
    pub password: Option<String>,
    pub overwrite: Overwrite,
    pub into_folder: IntoFolder,
    pub filename_encoding: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressArgs {
    pub inputs: Vec<PathBuf>,
    pub dest_path: PathBuf,
    pub format: WriteFormat,
    pub level: Level,
    pub password: Option<String>,
    pub encrypt_names: Option<bool>,
    pub solid: Option<bool>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TaskEvent {
    Queued {
        task_id: String,
    },
    Started {
        task_id: String,
        kind: &'static str,
        title: String,
    },
    Progress {
        task_id: String,
        bytes_done: u64,
        bytes_total: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        current: Option<String>,
        speed_bps: u64,
        eta_sec: Option<u64>,
    },
    NeedPassword {
        task_id: String,
        wrong: bool,
    },
    Done {
        task_id: String,
        output_path: String,
        warnings: Vec<String>,
    },
    Failed {
        task_id: String,
        code: &'static str,
        message: String,
    },
    Cancelled {
        task_id: String,
    },
}
impl TaskEvent {
    pub fn id(&self) -> &str {
        match self {
            Self::Queued { task_id }
            | Self::Started { task_id, .. }
            | Self::Progress { task_id, .. }
            | Self::NeedPassword { task_id, .. }
            | Self::Done { task_id, .. }
            | Self::Failed { task_id, .. }
            | Self::Cancelled { task_id } => task_id,
        }
    }

    pub fn terminal(&self) -> bool {
        !matches!(
            self,
            Self::Queued { .. } | Self::Started { .. } | Self::Progress { .. }
        )
    }
}
