use super::*;
use std::{env, process::Command, time::SystemTime};

const UI: &[Asset] = &[Asset { path: "index.html", bytes: b"hello" }, Asset { path: "js/app.js", bytes: b"ready" }];

fn root() -> PathBuf {
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos();
    let dir = env::temp_dir().join(format!("wae-assets-test-{}-{stamp}-{:?}", std::process::id(), std::thread::current().id()));
    fs::create_dir(&dir).unwrap();
    dir
}

#[test]
fn repairs_nonempty_directory_and_missing_or_corrupt_files() {
    let root = root();
    let dir = materialize(&root, UI).unwrap();
    for path in [".complete", "js/app.js"] {
        fs::remove_file(dir.join(path)).unwrap();
        assert_eq!(materialize(&root, UI).unwrap(), dir);
        assert!(dir.join(".complete").is_file());
        assert_eq!(fs::read(dir.join("js/app.js")).unwrap(), b"ready");
    }
    fs::write(dir.join("index.html"), b"wrong").unwrap();
    assert_eq!(materialize(&root, UI).unwrap(), dir);
    assert_eq!(fs::read(dir.join("index.html")).unwrap(), b"hello");
}

#[test]
fn same_length_updates_keep_live_bundles_distinct() {
    let root = root();
    let old = materialize(&root, UI).unwrap();
    let new = materialize(&root, &[UI[0], Asset { path: "js/app.js", bytes: b"other" }]).unwrap();
    assert_ne!(old, new);
    assert_eq!(fs::read(old.join("js/app.js")).unwrap(), b"ready");
    assert_eq!(fs::read(new.join("js/app.js")).unwrap(), b"other");
}

#[test]
fn rejects_bad_inputs_before_writing() {
    let root = root();
    assert_eq!(materialize(&root, &[]).unwrap_err().code, "embedded_assets_empty");
    for path in ["../outside", "/abs", "C:/file", "a//b", ".COMPLETE", "a/./b", "a\\b"] {
        assert_eq!(materialize(&root, &[Asset { path, bytes: b"x" }]).unwrap_err().code, "embedded_assets_path");
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[test]
fn simultaneous_processes_repair_once() {
    const CHILD: &str = "WAE_ASSETS_TEST_CHILD_ROOT";
    if let Some(root) = env::var_os(CHILD) {
        let dir = materialize(Path::new(&root), UI).unwrap();
        assert_eq!(fs::read(dir.join("js/app.js")).unwrap(), b"ready");
        return;
    }
    let root = root();
    let dir = materialize(&root, UI).unwrap();
    fs::remove_file(dir.join(".complete")).unwrap();
    let mut children: Vec<_> = (0..6)
        .map(|_| {
            Command::new(env::current_exe().unwrap())
                .args(["--exact", "tests::simultaneous_processes_repair_once"])
                .env(CHILD, &root)
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in &mut children {
        assert!(child.wait().unwrap().success());
    }
    assert!(dir.join(".complete").is_file());
    let old: Vec<_> = fs::read_dir(&root).unwrap().flatten().map(|e| e.path().join("incomplete")).filter(|p| p.exists()).collect();
    assert_eq!(old.len(), 1);
    assert_eq!(fs::read(old[0].join("index.html")).unwrap(), b"hello");
}
