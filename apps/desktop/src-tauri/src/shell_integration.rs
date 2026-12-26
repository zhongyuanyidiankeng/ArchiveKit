//! Classic Explorer cascading menus. Production passes HKCU, tests pass a
//! private application hive. Only the eight fixed ArchiveKit roots are owned.
use ac_engine::{error::map_io, ArchiveError};
use std::io::{self, ErrorKind};
use winreg::{RegKey, HKCU};

type Verbs = &'static [(&'static str, &'static str)];
const READ: Verbs = &[
    ("open", "用 ArchiveKit 打开"),
    ("extract-here", "解压到此处"),
    ("extract-folder", "解压到同名文件夹"),
    ("extract-dialog", "解压到…"),
];
const WRITE: Verbs = &[
    ("compress-dialog", "添加到压缩包…"),
    ("compress-quick", "压缩为同名 ZIP"),
    ("compress-quick-7z", "压缩为同名 7Z"),
];
const OWNER: &str = "com.archivekit.desktop";
const MARK: &str = "ArchiveKitOwner";
const EXE: &str = "ArchiveKitExecutable";
const CREATED: &str = "ArchiveKitCreatedParents";

fn menus() -> impl Iterator<Item = (String, Verbs)> {
    ["zip", "7z", "rar", "tar", "gz", "tgz"]
        .into_iter()
        .map(|ext| {
            (
                format!(r"Software\Classes\SystemFileAssociations\.{ext}\shell\ArchiveKit"),
                READ,
            )
        })
        .chain(
            ["*", "Directory"]
                .into_iter()
                .map(|class| (format!(r"Software\Classes\{class}\shell\ArchiveKit"), WRITE)),
        )
}

fn optional<T>(result: io::Result<T>) -> Result<Option<T>, ArchiveError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(map_io(err)),
    }
}

fn owned(key: &RegKey) -> Result<bool, ArchiveError> {
    Ok(optional(key.get_value::<String, _>(MARK))?.as_deref() == Some(OWNER))
}

fn command(exe: &str, action: &str) -> String {
    format!(r#""{exe}" --{action} "%1""#)
}

fn verb_path(index: usize, action: &str) -> String {
    format!(r"shell\{index:02}-{action}")
}

pub fn installed(root: &RegKey, exe: &str) -> Result<bool, ArchiveError> {
    for (path, verbs) in menus() {
        let Some(menu) = optional(root.open_subkey(path))? else {
            return Ok(false);
        };
        if !owned(&menu)? || optional(menu.get_value::<String, _>(EXE))?.as_deref() != Some(exe) {
            return Ok(false);
        }
        for (i, (action, _)) in verbs.iter().enumerate() {
            let path = format!(r"{}\command", verb_path(i, action));
            let Some(key) = optional(menu.open_subkey(path))? else {
                return Ok(false);
            };
            if optional(key.get_value::<String, _>(""))? != Some(command(exe, action)) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn write(menu: &RegKey, exe: &str, verbs: Verbs) -> Result<(), ArchiveError> {
    let icon = format!(r#""{exe}",0"#);
    menu.set_value(MARK, &OWNER)?;
    menu.set_value(EXE, &exe)?;
    menu.set_value("MUIVerb", &"ArchiveKit")?;
    menu.set_value("Icon", &icon)?;
    menu.set_value("SubCommands", &"")?;
    for (i, (action, label)) in verbs.iter().enumerate() {
        let (key, _) = menu.create_subkey(verb_path(i, action))?;
        key.set_value("MUIVerb", label)?;
        key.set_value("Icon", &icon)?;
        key.set_value("MultiSelectModel", &"Document")?;
        key.create_subkey("command")?
            .0
            .set_value("", &command(exe, action))?;
    }
    Ok(())
}

// Count only missing ancestors below Software\Classes. Remove them on uninstall
// only when they are still empty. Never recursively delete a shared parent.
fn parents(path: &str) -> impl Iterator<Item = &str> {
    path.rmatch_indices('\\')
        .map(|(n, _)| &path[..n])
        .take_while(|p| *p != r"Software\Classes")
}

fn remove(root: &RegKey, path: &str, count: u32) -> Result<(), ArchiveError> {
    optional(root.delete_subkey_all(path))?;
    for parent in parents(path).take(count as usize) {
        if let Some(key) = optional(root.open_subkey(parent))? {
            let info = key.query_info()?;
            if info.sub_keys != 0 || info.values != 0 {
                break;
            }
            drop(key);
            optional(root.delete_subkey(parent))?;
        }
    }
    Ok(())
}

pub fn apply(root: &RegKey, exe: &str, enabled: bool) -> Result<(), ArchiveError> {
    let mut plan = Vec::new();
    for (path, verbs) in menus() {
        let mut count = 0;
        let prior = if let Some(menu) = optional(root.open_subkey(&path))? {
            if !owned(&menu)? {
                if enabled {
                    return Err(ArchiveError::Io(format!("menu already in use: {path}")));
                }
                continue;
            }
            let previous: String = menu.get_value(EXE)?;
            if !enabled && previous != exe {
                continue;
            }
            count = menu.get_value::<u32, _>(CREATED)?;
            Some(previous)
        } else {
            if !enabled {
                continue;
            }
            None
        };
        plan.push((path, verbs, prior, count));
    }
    if !enabled {
        // The first extension may have created SystemFileAssociations itself.
        for (path, _, _, count) in plan.into_iter().rev() {
            remove(root, &path, count)?;
        }
        return Ok(());
    }
    let mut changes = Vec::new();
    let result = (|| {
        for (path, verbs, prior, mut count) in plan {
            if prior.is_none() {
                for parent in parents(&path) {
                    if optional(root.open_subkey(parent))?.is_some() {
                        break;
                    }
                    count += 1;
                }
            }
            let (key, disposition) = root.create_subkey(&path).map_err(map_io)?;
            if disposition == winreg::enums::REG_OPENED_EXISTING_KEY && !owned(&key)? {
                return Err(ArchiveError::Io(format!("menu already in use: {path}")));
            }
            changes.push((path, verbs, prior, count));
            key.set_value(CREATED, &count)?;
            write(&key, exe, verbs)?;
        }
        Ok(())
    })();
    if result.is_err() {
        for (path, verbs, prior, count) in changes.into_iter().rev() {
            if let Some(previous) = prior {
                if let Ok((key, _)) = root.create_subkey(path) {
                    let _ = write(&key, &previous, verbs);
                }
            } else {
                let _ = remove(root, &path, count);
            }
        }
    }
    result
}

fn executable() -> Result<String, ArchiveError> {
    std::env::current_exe()?
        .into_os_string()
        .into_string()
        .map_err(|_| ArchiveError::Io("non-Unicode executable path".into()))
}

pub fn enabled() -> Result<bool, ArchiveError> {
    installed(HKCU, &executable()?)
}

pub fn set(enabled: bool) -> Result<(), ArchiveError> {
    apply(HKCU, &executable()?, enabled)
}
