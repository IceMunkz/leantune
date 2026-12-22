//! Every prompt in `prompts/` must send the AI to a hosted rules file, and
//! nothing Leantune offers may be an overclock.

use std::fs;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
const RULES: &str = "https://icemunkz.github.io/leantune/rules.txt";
const EASY_RULES: &str = "https://icemunkz.github.io/leantune/easy/rules.txt";

fn read(path: &str) -> String {
    fs::read_to_string(format!("{ROOT}{path}")).unwrap().replace("\r\n", "\n")
}

/// (file name, the text people paste) for every prompt.
fn prompts() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for f in fs::read_dir(format!("{ROOT}prompts")).unwrap() {
        let name = f.unwrap().file_name().into_string().unwrap();
        let text = read(&format!("prompts/{name}"));
        if let Some((_, rest)) = text.split_once("```text\n") {
            out.push((name, rest.split("```").next().unwrap().to_string()));
        }
    }
    out
}

#[test]
fn every_prompt_starts_with_the_hosted_rules() {
    let all = prompts();
    assert!(all.len() >= 13, "only {} prompts found", all.len());
    for (name, text) in all {
        let url = if name == "easy-mode.md" { EASY_RULES } else { RULES };
        let first = text.lines().next().unwrap();
        assert!(first.contains(url), "{name} must start by getting {url}, not: {first}");
        assert!(text.contains("END OF RULES"), "{name} must have the AI read to the end of the rules");
    }
}

#[test]
fn both_rules_files_are_complete() {
    for path in ["docs/rules.txt", "docs/easy/rules.txt"] {
        let text = read(path);
        assert!(text.is_ascii(), "{path} must stay ASCII: Windows PowerShell can garble the rest");
        assert!(text.trim_end().ends_with("END OF RULES"), "{path}: the last line shows the AI it got all of it");
        for must in ["verclock", "undervolt", "confirm", "Defender", "1000 Hz", "DLSS"] {
            assert!(text.contains(must), "{path} lost its rule about {must}");
        }
    }
    // The AI builds catalog links from this list.
    let rules = read("docs/rules.txt");
    for f in fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/catalog")).unwrap() {
        let name = f.unwrap().file_name().into_string().unwrap();
        assert!(name == "guides.toml" || rules.contains(&name), "docs/rules.txt doesn't list {name}");
    }
}

#[test]
fn the_catalog_has_no_overclocks() {
    const BANNED: &[&str] = &["overclock", "undervolt", "curve optimizer", "voltage"];
    for t in leantune_catalog::builtin().unwrap().tweaks {
        // Notes may warn about overclocks; what a tweak tells people to do may not be one.
        let does = format!("{} {} {}", t.id, t.name, t.manual_steps.as_deref().unwrap_or_default()).to_lowercase();
        for b in BANNED {
            assert!(!does.contains(b), "{} tells people to {b}", t.id);
        }
    }
}
