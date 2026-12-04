//! Guard: no Leantune code may ask Windows for a handle that can read or
//! write another process's memory, or run code inside it. Anti-cheat (EAC,
//! BattlEye, Vanguard) flags exactly those handles on the game process, so
//! one stray right in a process scan could look like a cheat. Leantune only
//! ever needs query, set-information, synchronize and terminate rights.

use std::path::{Path, PathBuf};

/// Built from pieces so this file doesn't match itself.
fn forbidden() -> Vec<String> {
    [
        ("PROCESS_", "VM_READ"),
        ("PROCESS_", "VM_WRITE"),
        ("PROCESS_", "VM_OPERATION"),
        ("PROCESS_", "ALL_ACCESS"),
        ("PROCESS_", "CREATE_THREAD"),
        ("PROCESS_", "DUP_HANDLE"),
        ("ReadProcess", "Memory"),
        ("WriteProcess", "Memory"),
        ("CreateRemote", "Thread"),
        ("VirtualAlloc", "Ex"),
        ("SetWindows", "HookEx"),
    ]
    .iter()
    .map(|(a, b)| format!("{a}{b}"))
    .collect()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        let name = e.file_name();
        if path.is_dir() {
            if name != "target" && name != "node_modules" && name != ".git" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_memory_access_rights_anywhere() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    rust_files(&root.join("src-tauri/src"), &mut files);
    assert!(files.len() > 20, "guard found too few source files; is the root right?");

    let words = forbidden();
    let mut hits = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap();
        for (i, line) in text.lines().enumerate() {
            for w in &words {
                if line.contains(w.as_str()) {
                    hits.push(format!("{}:{}: {w}", f.display(), i + 1));
                }
            }
        }
    }
    assert!(
        hits.is_empty(),
        "anti-cheat-unsafe process access found (games' anti-cheat flags these):\n{}",
        hits.join("\n")
    );
}
