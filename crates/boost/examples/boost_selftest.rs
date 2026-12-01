//! Closes and relaunches a throwaway `ping` this example starts itself, to
//! check close_app / relaunch / command-line capture. Touches nothing else.
//! `cargo run -p leantune-boost --example boost_selftest`
use std::time::Duration;

fn find_ping() -> Option<leantune_boost::ProcInfo> {
    leantune_boost::scan_processes().into_iter().find(|p| p.name.eq_ignore_ascii_case("PING.EXE"))
}

fn main() {
    let mut child = std::process::Command::new(r"C:/Windows/System32/PING.EXE")
        .args(["-n", "120", "127.0.0.7"])
        .spawn()
        .expect("spawn ping");
    std::thread::sleep(Duration::from_millis(500));
    let me = leantune_boost::scan_processes().into_iter().find(|p| p.pid == child.id()).expect("see ping");
    println!("found pid {} console={} path={:?}", me.pid, me.console, me.path);
    let group = leantune_boost::AppGroup {
        key: "ping.exe".into(),
        name: me.name.clone(),
        path: me.path.clone(),
        root_pids: vec![me.pid],
        pids: vec![me.pid],
        private_bytes: me.private_bytes,
        has_window: false,
        packaged: false,
        protected: None,
        keep_by_default: false,
    };
    let closed = leantune_boost::close_app(&group).expect("close");
    let _ = child.wait();
    println!("closed; command line captured: {:?}", closed.command_line);
    let still = leantune_boost::scan_processes().into_iter().any(|p| p.pid == me.pid);
    println!("old pid still running: {still}");
    leantune_boost::relaunch(&closed).expect("relaunch");
    std::thread::sleep(Duration::from_millis(500));
    let again = find_ping().expect("relaunched ping");
    println!("relaunched as pid {}", again.pid);
    // Clean up the relaunched copy.
    let _ = std::process::Command::new("taskkill").args(["/PID", &again.pid.to_string(), "/F"]).output();
    let gone = !leantune_boost::scan_processes().into_iter().any(|p| p.pid == again.pid);
    println!("cleaned up: {gone}");
}
