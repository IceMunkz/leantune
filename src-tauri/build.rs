//! Embeds the requireAdministrator manifest and registers the app commands so
//! the capability file can allow exactly these (nothing else is reachable
//! from the WebView). The command list comes from `src/main.rs`.

/// The app's commands, read from `generate_handler!` in `src/main.rs` so this
/// list can't fall behind it. Each one also needs an `allow-<name>` entry in
/// `capabilities/main.json`; the build fails if one is missing, because Tauri
/// would otherwise reject the call at run time ("not allowed by ACL").
fn app_commands() -> Vec<String> {
    let main = std::fs::read_to_string("src/main.rs").expect("read src/main.rs");
    let start = main.find("generate_handler![").expect("generate_handler! in src/main.rs");
    let body = &main[start + "generate_handler![".len()..];
    let body = &body[..body.find(']').expect("end of generate_handler!")];
    // Drop line comments first, so a comment can't swallow the next name.
    let body: String = body.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("
");
    let commands: Vec<String> = body
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.rsplit("::").next().unwrap_or(s).to_string())
        .collect();
    assert!(!commands.is_empty(), "no commands found in generate_handler!");
    commands
}

fn check_capability(commands: &[String]) {
    let cap = std::fs::read_to_string("capabilities/main.json").expect("read capabilities/main.json");
    let missing: Vec<String> = commands
        .iter()
        .map(|c| format!("allow-{}", c.replace('_', "-")))
        .filter(|p| !cap.contains(&format!("\"{p}\"")))
        .collect();
    assert!(
        missing.is_empty(),
        "capabilities/main.json doesn't allow these commands (the app would refuse them): {}",
        missing.join(", ")
    );
}

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=src/main.rs");
    println!("cargo:rerun-if-changed=capabilities/main.json");
    let commands = app_commands();
    check_capability(&commands);
    let commands: &'static [&'static str] =
        Box::leak(commands.into_iter().map(|c| &*Box::leak(c.into_boxed_str())).collect::<Vec<_>>().into_boxed_slice());
    println!("cargo:rerun-if-env-changed=LEANTUNE_AS_INVOKER");
    // Dev only: `LEANTUNE_AS_INVOKER=1` builds a copy that runs without admin,
    // so it can be tested and driven from a normal shell. Combine with
    // `--config src-tauri/tauri.dev-unelevated.conf.json` (own identifier, so it
    // doesn't hand off to an installed, elevated instance). Applying tweaks
    // fails in such a build; reading status works.
    let mut manifest = include_str!("app.manifest").to_string();
    if std::env::var_os("LEANTUNE_AS_INVOKER").is_some() {
        manifest = manifest.replace("requireAdministrator", "asInvoker");
    }
    let windows = tauri_build::WindowsAttributes::new().app_manifest(manifest);
    let attributes = tauri_build::Attributes::new()
        .windows_attributes(windows)
        .app_manifest(tauri_build::AppManifest::new().commands(commands));
    tauri_build::try_build(attributes).expect("tauri-build failed");
}
