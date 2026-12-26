use super::{commands, dto::*, launch::*, settings::*, tasks::*};
use std::sync::{mpsc, Arc};
use std::time::Duration;
use tauri::ipc::{InvokeResponseBody, IpcResponse};

#[cfg(windows)]
#[test]
fn shell_registry_snapshot_roundtrip() {
    use super::shell_integration::{apply, installed};
    use winreg::RegKey;
    let root = temp_root();
    let hive = RegKey::load_app_key(root.join("shell.dat"), true).unwrap();
    let exe = r"C:\Program Files\归档工具\ArchiveKit.exe";
    let unrelated = r"Software\Classes\*\shell\Other";
    hive.create_subkey(unrelated)
        .unwrap()
        .0
        .set_value("", &"keep")
        .unwrap();
    assert!(!installed(&hive, exe).unwrap());
    apply(&hive, exe, true).unwrap();
    apply(&hive, exe, true).unwrap();
    assert!(installed(&hive, exe).unwrap());
    let mut roots = vec!["*".to_string(), "Directory".into()];
    for ext in ["zip", "7z", "rar", "tar", "gz", "tgz"] {
        roots.push(format!(r"SystemFileAssociations\.{ext}"));
    }
    let mut snapshot = Vec::new();
    for class in &roots {
        let key = hive
            .open_subkey(format!(r"Software\Classes\{class}\shell\ArchiveKit"))
            .unwrap();
        assert_eq!(
            key.get_value::<String, _>("Icon").unwrap(),
            format!(r#""{exe}",0"#)
        );
        assert_eq!(key.get_value::<String, _>("SubCommands").unwrap(), "");
        let verbs = key.open_subkey("shell").unwrap();
        let mut commands = Vec::new();
        for name in verbs.enum_keys() {
            let verb = verbs.open_subkey(name.unwrap()).unwrap();
            assert!(!verb.get_value::<String, _>("MUIVerb").unwrap().is_empty());
            let cmd: String = verb.open_subkey("command").unwrap().get_value("").unwrap();
            let flag = cmd
                .strip_prefix(&format!(r#""{exe}" "#))
                .unwrap()
                .strip_suffix(r#" "%1""#)
                .unwrap();
            assert!(parse(&[flag.to_owned(), "中文 file.txt".into()], &root).is_some());
            commands.push(flag.to_owned());
            snapshot.push(cmd);
        }
        commands.sort();
        if class.starts_with("SystemFileAssociations") {
            assert_eq!(
                commands,
                [
                    "--extract-dialog",
                    "--extract-folder",
                    "--extract-here",
                    "--open"
                ]
            );
        } else {
            assert_eq!(
                commands,
                [
                    "--compress-dialog",
                    "--compress-quick",
                    "--compress-quick-7z"
                ]
            );
        }
    }
    assert_eq!(snapshot.len(), 30);
    let other_exe = r"D:\Other\ArchiveKit.exe";
    apply(&hive, other_exe, true).unwrap();
    assert!(installed(&hive, other_exe).unwrap());
    apply(&hive, exe, false).unwrap();
    assert!(installed(&hive, other_exe).unwrap());
    apply(&hive, other_exe, false).unwrap();
    apply(&hive, other_exe, false).unwrap();
    for class in roots {
        assert_eq!(
            hive.open_subkey(format!(r"Software\Classes\{class}\shell\ArchiveKit"))
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::NotFound
        );
    }
    assert_eq!(
        hive.open_subkey(unrelated)
            .unwrap()
            .get_value::<String, _>("")
            .unwrap(),
        "keep"
    );
    // The empty parents introduced by registration must also disappear.
    for parent in [
        r"Software\Classes\SystemFileAssociations",
        r"Software\Classes\Directory",
    ] {
        assert_eq!(
            hive.open_subkey(parent).unwrap_err().kind(),
            std::io::ErrorKind::NotFound,
            "leftover parent {parent}"
        );
    }
    // A shared parent populated after registration must survive uninstall.
    apply(&hive, exe, true).unwrap();
    let shared = r"Software\Classes\SystemFileAssociations\.zip\shell";
    hive.create_subkey(shared)
        .unwrap()
        .0
        .set_value("OtherOwner", &"keep")
        .unwrap();
    apply(&hive, exe, false).unwrap();
    assert_eq!(
        hive.open_subkey(shared)
            .unwrap()
            .get_value::<String, _>("OtherOwner")
            .unwrap(),
        "keep"
    );
    let occupied = r"Software\Classes\Directory\shell\ArchiveKit";
    hive.create_subkey(occupied)
        .unwrap()
        .0
        .set_value("", &"foreign")
        .unwrap();
    assert!(apply(&hive, exe, true).is_err());
    assert!(hive
        .open_subkey(r"Software\Classes\*\shell\ArchiveKit")
        .is_err());
    apply(&hive, exe, false).unwrap();
    assert_eq!(
        hive.open_subkey(occupied)
            .unwrap()
            .get_value::<String, _>("")
            .unwrap(),
        "foreign"
    );
    drop(hive);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn shell_quick_formats_are_independent() {
    let root = temp_root();
    let tasks = TaskManager::new().unwrap();
    let mini = super::mini::MiniSession::default();
    let (send, rx) = events();
    mini.attach(send).unwrap();
    for (flag, file) in [
        ("--compress-quick-7z", "七.txt"),
        ("--compress-quick", "zip.txt"),
        ("--compress-quick-7z", "two.txt"),
    ] {
        std::fs::write(root.join(file), b"shell").unwrap();
        let request = parse(&[flag.into(), file.into()], &root).unwrap();
        assert!(request.quick());
        mini.start(&tasks, request, Overwrite::Rename).unwrap();
    }
    for _ in 0..2 {
        assert!(matches!(terminal(&rx), TaskEvent::Done { .. }));
    }
    let seven = commands::inspect(root.join("七.7z"), None, None).unwrap();
    assert_eq!(seven.format, "7z");
    assert_eq!(seven.entry_count, 2);
    assert_eq!(
        commands::inspect(root.join("zip.zip"), None, None)
            .unwrap()
            .entry_count,
        1
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn quick_starts_without_window_and_replays_only_shell_jobs() {
    use super::mini::MiniSession;
    let root = temp_root();
    let tasks = TaskManager::new().unwrap();
    let mini = MiniSession::default();
    std::fs::write(root.join("first file.txt"), b"mini").unwrap();
    std::fs::write(root.join("second.txt"), b"also included").unwrap();
    let request = parse(&["--compress-quick".into(), "first file.txt".into()], &root).unwrap();
    assert!(request.quick());
    mini.start(&tasks, request, Overwrite::Rename).unwrap();
    mini.start(
        &tasks,
        parse(&["--compress-quick".into(), "second.txt".into()], &root).unwrap(),
        Overwrite::Rename,
    )
    .unwrap();
    let (send, rx) = events();
    mini.attach(send).unwrap();
    let TaskEvent::Done {
        task_id,
        output_path,
        ..
    } = terminal(&rx)
    else {
        panic!("compress failed")
    };
    assert_eq!(
        std::path::Path::new(&output_path),
        root.join("first file.zip")
    );
    assert!(mini.can_close(&task_id));
    assert_eq!(
        commands::inspect(root.join("first file.zip"), None, None)
            .unwrap()
            .entry_count,
        2
    );
    let request = parse(
        &[
            "--extract-folder".into(),
            "first file.zip".into(),
            "missing.zip".into(),
        ],
        &root,
    )
    .unwrap();
    mini.start(&tasks, request, Overwrite::Rename).unwrap();
    assert!(!mini.can_close(&task_id));
    assert!(matches!(terminal(&rx), TaskEvent::Done { .. }));
    assert!(matches!(terminal(&rx), TaskEvent::Failed { .. }));
    assert_eq!(
        std::fs::read(root.join("first file/first file.txt")).unwrap(),
        b"mini"
    );
    let (late, replay) = events();
    mini.attach(late).unwrap();
    for _ in 0..2 {
        assert!(matches!(terminal(&replay), TaskEvent::Done { .. }));
    }
    let TaskEvent::Failed {
        task_id: failed, ..
    } = terminal(&replay)
    else {
        panic!("missing failure")
    };
    assert!(!mini.can_close(&failed));
    assert!(!mini.busy());
    mini.dismiss(&task_id).unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn cancelled_batch_does_not_swallow_the_next_launch() {
    let root = temp_root();
    let tasks = TaskManager::new().unwrap();
    let mini = super::mini::MiniSession::default();
    let (release, hold) = mpsc::channel();
    let (listener, _rx) = events();
    tasks
        .submit("extract", "hold queue".into(), listener, move |_| {
            hold.recv_timeout(Duration::from_secs(10)).unwrap();
            Ok(("out".into(), vec![]))
        })
        .unwrap();
    let (listener, rx) = events();
    mini.attach(listener).unwrap();
    let quick = |file: &str| {
        std::fs::write(root.join(file), b"queued").unwrap();
        mini.start(
            &tasks,
            parse(&["--compress-quick".into(), file.into()], &root).unwrap(),
            Overwrite::Rename,
        )
        .unwrap();
    };
    quick("cancel.txt");
    let cancelled = next(&rx).id().to_owned();
    tasks.cancel(&cancelled).unwrap();
    quick("keep.txt");
    release.send(()).unwrap();
    assert!(matches!(terminal(&rx), TaskEvent::Cancelled { .. }));
    assert!(
        matches!(next(&rx), TaskEvent::Started { .. }),
        "new selection must have its own job"
    );
    assert!(matches!(terminal(&rx), TaskEvent::Done { .. }));
    assert!(root.join("keep.zip").is_file());
    assert!(!root.join("cancel.zip").exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn mini_password_retry_replays_only_quick_jobs() {
    let root = temp_root();
    let tasks = TaskManager::new().unwrap();
    let mini = super::mini::MiniSession::default();
    std::fs::write(root.join("first file.txt"), b"mini").unwrap();
    let encrypted = root.join("secret.zip");
    let (listener, rx) = events();
    commands::compress(
        &tasks,
        CompressArgs {
            inputs: vec![root.join("first file.txt")],
            dest_path: encrypted,
            format: WriteFormat::Zip,
            level: Level::Fast,
            password: Some("secret".into()),
            encrypt_names: None,
            solid: None,
        },
        listener,
    )
    .unwrap();
    assert!(matches!(terminal(&rx), TaskEvent::Done { .. }));
    mini.start(
        &tasks,
        parse(&["--extract-here".into(), "secret.zip".into()], &root).unwrap(),
        Overwrite::Rename,
    )
    .unwrap();
    let (late, retry_events) = events();
    mini.attach(late).unwrap();
    let TaskEvent::NeedPassword {
        task_id: retry_id,
        wrong: false,
    } = terminal(&retry_events)
    else {
        panic!("expected password request")
    };
    assert!(!mini.can_close(&retry_id));
    mini.retry(&tasks, &retry_id, "wrong".into()).unwrap();
    let TaskEvent::NeedPassword {
        task_id: wrong_id,
        wrong: true,
    } = terminal(&retry_events)
    else {
        panic!("expected wrong password")
    };
    mini.retry(&tasks, &wrong_id, "secret".into()).unwrap();
    let TaskEvent::Done {
        task_id: retry_done,
        ..
    } = terminal(&retry_events)
    else {
        panic!("retry failed")
    };
    assert!(mini.can_close(&retry_done));
    assert_eq!(
        std::fs::read(root.join("secret/first file.txt")).unwrap(),
        b"mini"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn window_config_and_quick_route() {
    use tauri::{test, Manager};
    let mut context = test::mock_context(test::noop_assets());
    let config: tauri::Config = InvokeResponseBody::Json(include_str!("../tauri.conf.json").into())
        .deserialize()
        .unwrap();
    assert!(config.app.windows.iter().all(|w| !w.create));
    context.config_mut().app.windows = config.app.windows;
    let (tx, rx) = mpsc::channel();
    let app = test::mock_builder()
        .manage(super::Opening::default())
        .manage(super::mini::MiniSession::default())
        .manage(TaskManager::new().unwrap())
        .invoke_handler(tauri::generate_handler![commands::attach_active_task])
        .channel_interceptor(move |_, _, _, event| {
            if let InvokeResponseBody::Json(data) = event {
                tx.send(data.clone()).unwrap();
            }
            true
        })
        .build(context)
        .unwrap();
    let root = temp_root();
    let request = parse(&["--extract-here".into(), "missing.zip".into()], &root);
    super::dispatch(app.handle(), request).unwrap();
    let window = app.get_webview_window("mini").unwrap();
    assert_eq!(window.label(), "mini");
    assert!(app.get_webview_window("main").is_none());
    test::get_ipc_response(
        &window,
        tauri::webview::InvokeRequest {
            cmd: "attach_active_task".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: "http://tauri.localhost/index.html#/mini".parse().unwrap(),
            body: tauri::ipc::InvokeBody::Json(
                InvokeResponseBody::Json(r#"{"events":"__CHANNEL__:45"}"#.into())
                    .deserialize()
                    .unwrap(),
            ),
            headers: Default::default(),
            invoke_key: test::INVOKE_KEY.into(),
        },
    )
    .unwrap();
    for expected in ["queued", "started", "failed"] {
        assert!(rx
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .contains(expected));
    }
    super::dispatch(app.handle(), None).unwrap();
    assert!(app.get_webview_window("main").is_some());
    std::fs::remove_dir_all(root).unwrap();
    for switch in [
        "--extract-here",
        "--extract-folder",
        "--compress-quick",
        "--compress-dialog",
    ] {
        let request = parse(
            &[switch.into(), "文件.txt".into()],
            std::path::Path::new("base"),
        )
        .unwrap();
        assert_eq!(request.quick(), switch != "--compress-dialog");
    }
}

fn json(value: impl IpcResponse) -> String {
    match value.body().unwrap() {
        InvokeResponseBody::Json(text) => text,
        _ => panic!("expected JSON"),
    }
}

#[test]
fn serde_dto_matches_contract() {
    assert_eq!(json(Overwrite::Replace), r#""overwrite""#);
    assert_eq!(
        json(TaskEvent::Progress {
            task_id: "42".into(),
            bytes_done: 5,
            bytes_total: 10,
            current: None,
            speed_bps: 8,
            eta_sec: Some(1)
        }),
        r#"{"type":"progress","taskId":"42","bytesDone":5,"bytesTotal":10,"speedBps":8,"etaSec":1}"#
    );
    assert_eq!(
        json(TaskEvent::NeedPassword {
            task_id: "x".into(),
            wrong: true
        }),
        r#"{"type":"needPassword","taskId":"x","wrong":true}"#
    );
    assert_eq!(
        json(EntryDto {
            path: "abc".into(),
            is_dir: false,
            size: 3,
            packed_size: None,
            mtime: None,
            encrypted: true
        }),
        r#"{"path":"abc","isDir":false,"size":3,"packedSize":null,"mtime":null,"encrypted":true}"#
    );
    let settings = json(Settings::default());
    assert!(settings.contains(r#""extractTarget":"besideArchive""#));
    assert!(settings.contains(r#""autoCloseMini":true"#));
}

fn events() -> (Listener, mpsc::Receiver<TaskEvent>) {
    let (send, recv) = mpsc::channel();
    (Arc::new(move |e| send.send(e).is_ok()), recv)
}
fn next(recv: &mpsc::Receiver<TaskEvent>) -> TaskEvent {
    recv.recv_timeout(Duration::from_secs(15)).unwrap()
}
fn terminal(recv: &mpsc::Receiver<TaskEvent>) -> TaskEvent {
    loop {
        let e = next(recv);
        if e.terminal() {
            return e;
        }
    }
}
#[test]
fn queue_cancel_panic_and_replay() {
    let tasks = TaskManager::new().unwrap();
    let (listener, rx) = events();
    let (tx, hold) = mpsc::channel();
    tasks
        .submit("compress", "one".into(), listener, move |_| {
            hold.recv_timeout(Duration::from_secs(10)).unwrap();
            panic!("simulated worker error");
        })
        .unwrap();
    assert!(matches!(next(&rx), TaskEvent::Queued { .. }));
    assert!(matches!(next(&rx), TaskEvent::Started { .. }));
    let (second, waiting) = events();
    let id = tasks
        .submit("extract", "two".into(), second, |_| {
            panic!("cancelled task ran")
        })
        .unwrap();
    assert!(matches!(next(&waiting), TaskEvent::Queued { .. }));
    assert!(waiting.try_recv().is_err());
    tasks.cancel(&id).unwrap();
    tx.send(()).unwrap();
    assert!(matches!(
        next(&rx),
        TaskEvent::Failed {
            code: "Internal",
            ..
        }
    ));
    assert!(matches!(next(&waiting), TaskEvent::Cancelled { .. }));
    let (third, ok) = events();
    tasks
        .submit("extract", "three".into(), third, |_| {
            Ok(("output".into(), vec![]))
        })
        .unwrap();
    assert!(matches!(terminal(&ok), TaskEvent::Done { .. }));
    let (late, replay) = events();
    tasks.attach(late).unwrap();
    assert!(matches!(next(&replay), TaskEvent::Queued { .. }));
    assert!(matches!(next(&replay), TaskEvent::Started { .. }));
    assert!(matches!(next(&replay), TaskEvent::Done { .. }));
}

#[test]
fn parses_shell_switches_and_merges_only_quick_compression() {
    for switch in ["--extract-here", "--extract-folder", "--compress-quick"] {
        let launch = parse(
            &[switch.into(), "foo bar.zip".into()],
            std::path::Path::new("base"),
        )
        .unwrap();
        assert_eq!(launch.action, &switch[2..]);
        assert_eq!(
            std::path::Path::new(&launch.paths[0]),
            std::path::Path::new("base").join("foo bar.zip")
        );
        let mut queue = LaunchQueue::default();
        let now = std::time::Instant::now();
        queue.push(launch.clone(), now);
        queue.push(launch.clone(), now + Duration::from_millis(399));
        queue.push(launch, now + Duration::from_millis(800));
        let queued = queue.take();
        assert_eq!(
            queued.len(),
            if switch == "--compress-quick" { 2 } else { 3 }
        );
    }
}

fn temp_root() -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "ac-m5-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    root
}

#[test]
fn settings_and_real_zip_roundtrip() {
    use std::fs;
    let root = temp_root();
    let config = root.join("config/settings.json");
    let mut settings = load(&config).unwrap();
    settings.custom_dir = root.display().to_string();
    save(&config, &settings).unwrap();
    settings.recent.push("sample.zip".into());
    save(&config, &settings).unwrap();
    assert_eq!(load(&config).unwrap(), settings);
    let src = root.join("sample.txt");
    fs::write(&src, b"real engine").unwrap();
    let zip = root.join("sample.zip");
    let out = root.join("out");
    let tasks = TaskManager::new().unwrap();
    let (listen, rx) = events();
    let create = CompressArgs {
        inputs: vec![src.clone()],
        dest_path: zip.clone(),
        format: WriteFormat::Zip,
        level: Level::Normal,
        password: None,
        encrypt_names: None,
        solid: None,
    };
    commands::compress(&tasks, create, listen).unwrap();
    assert!(matches!(terminal(&rx), TaskEvent::Done { .. }));
    let info = commands::inspect(zip.clone(), None, None).unwrap();
    assert_eq!(info.entries[0].path, "sample.txt");
    assert_eq!(info.total_size, 11);
    let original = fs::read(&zip).unwrap();
    fs::write(&src, b"second version").unwrap();
    let (listen, rx) = events();
    commands::compress(
        &tasks,
        CompressArgs {
            inputs: vec![src],
            dest_path: zip.clone(),
            format: WriteFormat::Zip,
            level: Level::Normal,
            password: None,
            encrypt_names: None,
            solid: None,
        },
        listen,
    )
    .unwrap();
    let TaskEvent::Done { output_path, .. } = terminal(&rx) else {
        panic!("expected second archive")
    };
    assert_eq!(fs::read(&zip).unwrap(), original);
    assert_eq!(
        std::path::Path::new(&output_path),
        root.join("sample (1).zip")
    );
    assert_eq!(
        commands::inspect(output_path.into(), None, None)
            .unwrap()
            .total_size,
        14
    );
    let (listen, rx) = events();
    let extract = ExtractArgs {
        archive_path: zip,
        dest_dir: out.clone(),
        entries: None,
        password: None,
        overwrite: Overwrite::Rename,
        into_folder: IntoFolder::Auto,
        filename_encoding: None,
    };
    commands::extract(&tasks, extract, listen).unwrap();
    let TaskEvent::Done { output_path, .. } = terminal(&rx) else {
        panic!("expected extracted folder")
    };
    assert_eq!(std::path::Path::new(&output_path), out.join("sample"));
    assert_eq!(
        fs::read(out.join("sample/sample.txt")).unwrap(),
        b"real engine"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn running_task_can_be_cancelled_and_replayed() {
    let tasks = TaskManager::new().unwrap();
    let (listen, rx) = events();
    let (release, wait) = mpsc::channel();
    let id = tasks
        .submit("extract", "cancel me".into(), listen, move |ctx| {
            for bytes_done in 1..=100 {
                (ctx.on_progress)(ac_engine::Progress {
                    bytes_done,
                    bytes_total: 200,
                    current: None,
                });
            }
            wait.recv_timeout(Duration::from_secs(10)).unwrap();
            assert!(ctx.cancel.load(std::sync::atomic::Ordering::Relaxed));
            Err(ac_engine::ArchiveError::Cancelled)
        })
        .unwrap();
    assert!(matches!(next(&rx), TaskEvent::Queued { .. }));
    assert!(matches!(next(&rx), TaskEvent::Started { .. }));
    for n in 1..=100 {
        assert!(matches!(next(&rx), TaskEvent::Progress { bytes_done, .. } if bytes_done == n));
    }
    let (late, replay) = events();
    tasks.attach(late).unwrap();
    assert_eq!(replay.try_iter().count(), 64);
    tasks.cancel(&id).unwrap();
    release.send(()).unwrap();
    assert!(matches!(next(&rx), TaskEvent::Cancelled { .. }));
    assert!(matches!(next(&replay), TaskEvent::Cancelled { .. }));
}

#[test]
fn ipc_encrypted_zip_roundtrip() {
    use tauri::{
        ipc::{CallbackFn, InvokeBody},
        test,
        webview::InvokeRequest,
    };
    let root = temp_root();
    let source = root.join("文件.txt");
    let zip = root.join("with space.zip");
    let dest = root.join("out");
    std::fs::write(&source, b"ArchiveKit IPC").unwrap();
    let (send, recv) = mpsc::channel();
    let app = test::mock_builder()
        .manage(TaskManager::new().unwrap())
        .invoke_handler(tauri::generate_handler![
            commands::start_compress,
            commands::open_archive,
            commands::start_extract
        ])
        .channel_interceptor(move |_, _, _, event| {
            if let InvokeResponseBody::Json(data) = event {
                send.send(data.clone()).unwrap();
            }
            true
        })
        .build(test::mock_context(test::noop_assets()))
        .unwrap();
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let invoke = |cmd: &str, body: String| {
        test::get_ipc_response(
            &window,
            InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: "http://tauri.localhost".parse().unwrap(),
                body: InvokeBody::Json(InvokeResponseBody::Json(body).deserialize().unwrap()),
                headers: Default::default(),
                invoke_key: test::INVOKE_KEY.into(),
            },
        )
        .unwrap()
    };
    let check_events = |id: String, expected: &str| {
        let next = || recv.recv_timeout(Duration::from_secs(15)).unwrap();
        assert!(next().contains(r#""type":"queued""#));
        assert!(next().contains(r#""type":"started""#));
        let mut progress = false;
        loop {
            let event = next();
            assert!(event.contains(&id));
            if event.contains(r#""type":"progress""#) {
                progress = true;
                continue;
            }
            assert!(event.contains(expected), "{event}");
            if expected == "done" {
                assert!(progress);
            }
            break;
        }
    };
    let result = invoke(
        "start_compress",
        format!(
            r#"{{"args":{{"inputs":[{}],"destPath":{},"format":"zip","level":"fast","password":"test"}},"events":"__CHANNEL__:42"}}"#,
            json(source),
            json(&zip)
        ),
    );
    check_events(result.deserialize().unwrap(), "done");
    let info = json(invoke(
        "open_archive",
        format!(r#"{{"path":{}}}"#, json(&zip)),
    ));
    assert!(info.contains(r#""encrypted":true"#));
    assert!(info.contains("文件.txt"));
    for (password, expected) in [("bad", r#""wrong":true"#), ("test", "done")] {
        let result = invoke(
            "start_extract",
            format!(
                r#"{{"args":{{"archivePath":{},"destDir":{},"overwrite":"rename","intoFolder":"auto","password":"{password}"}},"events":"__CHANNEL__:43"}}"#,
                json(&zip),
                json(&dest)
            ),
        );
        check_events(result.deserialize().unwrap(), expected);
    }
    assert_eq!(
        std::fs::read(dest.join("with space/文件.txt")).unwrap(),
        b"ArchiveKit IPC"
    );
    std::fs::remove_dir_all(root).unwrap();
}
