use super::*;
use tempfile::TempDir;

fn profile() -> (TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().to_path_buf(), vec![]).unwrap();
    (dir, store)
}

#[test]
fn reads_python_settings_and_recovers_fields_independently() {
    let (_dir, store) = profile();
    assert_eq!(store.load_settings().unwrap().settings, Settings::default());
    let path = store.root().join(CONFIG);
    fs::write(
        &path,
        br#"{"delay": 1.05, "threshold": 0.91, "auto_deactivate": false, "close_to_tray": false,
             "log_visible": false, "lang": "es", "pos": [-1340, 28]}"#,
    )
    .unwrap();
    assert_eq!(
        store.load_settings().unwrap().settings,
        Settings {
            delay: 1.05,
            threshold: 0.91,
            auto_deactivate: false,
            close_to_tray: false,
            log_visible: false,
            lang: Language::Es,
            pos: Some([-1340, 28]),
        }
    );
    fs::write(
        &path,
        br#"{"delay": 1e9999, "threshold": " 1.25 ", "auto_deactivate": "false",
             "close_to_tray": false, "log_visible": null, "lang": "ES", "pos": [-101.9, 30.8]}"#,
    )
    .unwrap();
    assert_eq!(
        store.load_settings().unwrap().settings,
        Settings {
            threshold: 0.99,
            close_to_tray: false,
            lang: Language::Es,
            pos: Some([-101, 30]),
            ..Settings::default()
        }
    );
    fs::write(
        path,
        br#"{"delay": -2, "threshold": 0.15, "lang": "fr", "pos": [2147483648, 0]}"#,
    )
    .unwrap();
    assert_eq!(
        store.load_settings().unwrap().settings,
        Settings {
            delay: 0.1,
            threshold: 0.50,
            ..Settings::default()
        }
    );
}

#[test]
fn preserves_bad_json_until_it_is_moved_aside() {
    let (_dir, store) = profile();
    let path = store.root().join(CONFIG);
    for damaged in [b"{\"delay\":".as_slice(), b"\xff", b"[]"] {
        fs::write(&path, damaged).unwrap();
        let loaded = store.load_settings().unwrap();
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(
            loaded.diagnostic.unwrap().kind(),
            io::ErrorKind::InvalidData
        );
        assert!(store.save_settings(&loaded.settings).is_err());
        assert_eq!(fs::read(&path).unwrap(), damaged);
    }
    fs::rename(&path, store.root().join("config.backup")).unwrap();
    store.save_settings(&Settings::default()).unwrap();
    assert!(store.load_settings().unwrap().diagnostic.is_none());
    assert_eq!(fs::read(store.root().join("config.backup")).unwrap(), b"[]");
}

#[test]
fn selects_documents_then_executable_directory_and_rejects_relative_paths() {
    let temp = tempfile::tempdir().unwrap();
    let exe = temp.path().join("install/LoLAutoQueue.exe");
    let profile = Store::for_installation(Some(temp.path().to_path_buf()), &exe).unwrap();
    assert_eq!(profile.root(), temp.path().join("Documents").join(APP_NAME));
    let invalid_home = temp.path().join("not-a-directory");
    fs::write(&invalid_home, b"file").unwrap();
    assert_eq!(
        Store::for_installation(Some(invalid_home), &exe)
            .unwrap()
            .root(),
        exe.parent().unwrap()
    );
    assert!(Store::new(PathBuf::from("."), vec![]).is_err());
}

#[test]
fn migrates_legacy_paths_without_touching_existing_files_or_statistics() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("profile");
    let exe_dir = temp.path().join("old/dist");
    let exe_parent = exe_dir.parent().unwrap();
    fs::create_dir_all(exe_dir.join("templates")).unwrap();
    let config = br#"{"lang":"es"}"#;
    fs::write(exe_parent.join(CONFIG), config).unwrap();
    fs::write(exe_dir.join(LEGACY_TEMPLATE), b"old calibration").unwrap();
    fs::write(exe_dir.join("stats.json"), b"historical").unwrap();
    fs::create_dir(&root).unwrap();
    fs::write(root.join("stats.json"), b"current").unwrap();
    let store = Store::new(root.clone(), vec![exe_dir.clone(), exe_parent.to_owned()]).unwrap();
    assert_eq!(store.template_png().unwrap().as_ref(), FACTORY_TEMPLATE);
    store.migrate_legacy().unwrap();
    assert_eq!(fs::read(root.join(CONFIG)).unwrap(), config);
    assert_eq!(store.template_png().unwrap().as_ref(), b"old calibration");
    fs::write(exe_dir.join(CONFIG), b"other settings").unwrap();
    fs::write(exe_dir.join(LEGACY_TEMPLATE), b"other template").unwrap();
    store.migrate_legacy().unwrap();
    assert_eq!(fs::read(root.join(CONFIG)).unwrap(), config);
    assert_eq!(store.template_png().unwrap().as_ref(), b"old calibration");
    assert_eq!(fs::read(root.join("stats.json")).unwrap(), b"current");
    assert_eq!(fs::read(exe_dir.join("stats.json")).unwrap(), b"historical");
}

#[test]
fn prefers_the_python_repository_when_run_from_cargo_target() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    let exe_dir = repo.join("rust-app/target/x86_64-pc-windows-msvc/release");
    fs::create_dir_all(&exe_dir).unwrap();
    fs::create_dir(repo.join("src")).unwrap();
    fs::create_dir(repo.join("templates")).unwrap();
    fs::write(repo.join("src/config_store.py"), b"").unwrap();
    fs::write(repo.join("pyproject.toml"), b"").unwrap();
    fs::write(repo.join(CONFIG), br#"{"lang":"es"}"#).unwrap();
    fs::write(repo.join(LEGACY_TEMPLATE), b"repository override").unwrap();
    fs::write(exe_dir.join(CONFIG), br#"{"lang":"en"}"#).unwrap();

    let store = Store::for_installation(
        Some(temp.path().join("home")),
        &exe_dir.join("LoLAutoQueue.exe"),
    )
    .unwrap();
    store.migrate_legacy().unwrap();
    assert_eq!(store.load_settings().unwrap().settings.lang, Language::Es);
    assert_eq!(
        store.template_png().unwrap().as_ref(),
        b"repository override"
    );
}

#[test]
fn migrates_from_the_rust_repository_when_run_from_cargo_target() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    let exe_dir = repo.join("target/x86_64-pc-windows-msvc/release");
    fs::create_dir_all(&exe_dir).unwrap();
    fs::create_dir(repo.join("src")).unwrap();
    fs::create_dir(repo.join("templates")).unwrap();
    fs::write(repo.join("src/data.rs"), b"").unwrap();
    fs::write(repo.join("Cargo.toml"), b"").unwrap();
    fs::write(repo.join("LoLAutoQueue.rc"), b"").unwrap();
    fs::write(repo.join(CONFIG), br#"{"lang":"es","delay":1.25}"#).unwrap();
    fs::write(repo.join(LEGACY_TEMPLATE), b"repository override").unwrap();
    fs::write(repo.join("stats.json"), b"historical").unwrap();

    let store = Store::for_installation(
        Some(temp.path().join("home")),
        &exe_dir.join("LoLAutoQueue.exe"),
    )
    .unwrap();
    store.migrate_legacy().unwrap();
    let settings = store.load_settings().unwrap().settings;
    assert_eq!(settings.lang, Language::Es);
    assert_eq!(settings.delay, 1.25);
    assert_eq!(
        store.template_png().unwrap().as_ref(),
        b"repository override"
    );
    assert_eq!(fs::read(repo.join("stats.json")).unwrap(), b"historical");
    assert!(!store.root().join("stats.json").exists());
}

#[test]
fn does_not_migrate_from_an_unrelated_rust_repository() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("other");
    let exe_dir = repo.join("target/x86_64-pc-windows-msvc/release");
    fs::create_dir_all(&exe_dir).unwrap();
    fs::create_dir(repo.join("src")).unwrap();
    fs::write(repo.join("src/data.rs"), b"").unwrap();
    fs::write(repo.join("Cargo.toml"), b"").unwrap();
    fs::write(repo.join(CONFIG), br#"{"lang":"es"}"#).unwrap();
    let store = Store::for_installation(
        Some(temp.path().join("home")),
        &exe_dir.join("LoLAutoQueue.exe"),
    )
    .unwrap();
    store.migrate_legacy().unwrap();
    assert!(!store.root().join(CONFIG).exists());
}

#[test]
fn commits_replacements_and_never_clobbers_migrations() {
    let (_dir, store) = profile();
    let path = store.root().join(CONFIG);
    store.save_settings(&Settings::default()).unwrap();
    assert_eq!(
        write_atomic(&path, b"migration lost the race", false)
            .unwrap_err()
            .kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(store.load_settings().unwrap().settings, Settings::default());
    store
        .save_settings(&Settings {
            delay: 1.236,
            lang: Language::Es,
            ..Settings::default()
        })
        .unwrap();
    assert_eq!(
        store.load_settings().unwrap().settings,
        Settings {
            delay: 1.24,
            lang: Language::Es,
            ..Settings::default()
        }
    );
    let directory = store.root().join("directory");
    fs::create_dir(&directory).unwrap();
    assert!(write_atomic(&directory, b"cannot replace directory", true).is_err());
    assert!(directory.is_dir());
    assert_eq!(fs::read_dir(store.root()).unwrap().count(), 2);
}
