//! Easy mode's script (`docs/easy/easy-mode.ps1`) carries its own copy of the
//! tweak list, because it runs on PCs without Leantune. This keeps that copy
//! equal to the catalog. After changing a recommended tweak, rewrite it with:
//! `LEANTUNE_WRITE_EASY=1 cargo test -p leantune-catalog --test easy_mode`

use leantune_core::model::{Action, Category, RegType, Risk, Tweak};
use serde_json::{json, Value};

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/easy/easy-mode.ps1");
const START: &str = "# <catalog>\n$TweakJson = @'\n";
const END: &str = "\n'@\n# </catalog>";
/// Safe, but only worth it on a PC with 8 GB of RAM or less.
const LOW_END: &[&str] = &["visual.best_performance_visual_effects"];

fn action(id: &str, a: &Action) -> Value {
    match a {
        Action::Registry { path, name, value_type, value } => {
            let kind = match value_type {
                RegType::Dword => "DWord",
                RegType::Qword => "QWord",
                RegType::String => "String",
                RegType::ExpandString => "ExpandString",
                RegType::MultiString => "MultiString",
                RegType::Binary => "Binary",
            };
            let value = match value_type {
                RegType::Binary => json!(value.as_str().unwrap().to_uppercase()),
                _ => value.clone(),
            };
            json!({ "kind": "set", "path": path, "name": name, "type": kind, "value": value })
        }
        Action::RegistryDelete { path, name: Some(name) } => {
            json!({ "kind": "delete", "path": path, "name": name })
        }
        Action::ScheduledTask { path, enabled: false } => json!({ "kind": "task", "path": path }),
        other => panic!("{id}: Easy mode's script can't do {other:?}"),
    }
}

fn line(t: &Tweak) -> String {
    json!({
        "id": t.id,
        "name": t.name,
        "min": t.min_build.unwrap_or(0),
        "max": t.max_build.unwrap_or(0),
        "power": t.category == Category::Power,
        "lowend": LOW_END.contains(&t.id.as_str()),
        "actions": t.actions.iter().map(|a| action(&t.id, a)).collect::<Vec<_>>(),
    })
    .to_string()
}

#[test]
fn easy_mode_script_matches_the_catalog() {
    let c = leantune_catalog::builtin().unwrap();
    let mut ids = leantune_catalog::autopilot_tweaks(&c, u32::MAX, false);
    ids.extend(LOW_END.iter().map(|s| s.to_string()));
    let lines: Vec<String> = ids
        .iter()
        .map(|id| c.tweak(id).unwrap())
        .filter(|t| t.risk == Risk::Safe)
        .map(line)
        .collect();
    let want = format!("[\n{}\n]", lines.join(",\n"));

    let script = std::fs::read_to_string(SCRIPT).unwrap().replace("\r\n", "\n");
    let a = script.find(START).expect("start marker") + START.len();
    let b = a + script[a..].find(END).expect("end marker");
    if std::env::var_os("LEANTUNE_WRITE_EASY").is_some() {
        std::fs::write(SCRIPT, format!("{}{want}{}", &script[..a], &script[b..])).unwrap();
        return;
    }
    assert!(script[a..b] == want, "docs/easy/easy-mode.ps1 is out of date; see the top of this test");
    // Windows PowerShell misreads anything else in a file without a BOM.
    assert!(script.is_ascii(), "docs/easy/easy-mode.ps1 must stay plain ASCII");
}
