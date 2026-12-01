//! Puts a throwaway `ping` this example starts itself into efficiency mode
//! and back, checking its priority each time. Touches nothing else.
//! `cargo run -p leantune-boost --example eco_selftest`
use std::time::Duration;

#[cfg(windows)]
fn priority_of(pid: u32) -> u32 {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{GetPriorityClass, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: plain calls on a handle we close right away.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).expect("open");
        let c = GetPriorityClass(h);
        let _ = CloseHandle(h);
        c
    }
}

#[cfg(windows)]
fn main() {
    let mut child = std::process::Command::new(r"C:/Windows/System32/PING.EXE")
        .args(["-n", "30", "127.0.0.7"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("spawn ping");
    std::thread::sleep(Duration::from_millis(300));
    let pid = child.id();
    println!("ping pid {pid}, priority before 0x{:x}", priority_of(pid));
    let t = leantune_boost::throttle(pid, "PING.EXE").expect("throttle");
    println!("throttled: priority now 0x{:x} (below normal = 0x4000), saved 0x{:x}", priority_of(pid), t.priority_class);
    assert_eq!(priority_of(pid), 0x4000);
    leantune_boost::unthrottle(&t).expect("unthrottle");
    println!("restored: priority now 0x{:x} (normal = 0x20)", priority_of(pid));
    assert_eq!(priority_of(pid), 0x20);
    // A record with the wrong start time (a reused pid) must be left alone.
    let again = leantune_boost::throttle(pid, "PING.EXE").expect("throttle");
    let stale = leantune_boost::Throttled { created: again.created + 1, ..again.clone() };
    leantune_boost::unthrottle(&stale).expect("stale unthrottle is a no-op");
    assert_eq!(priority_of(pid), 0x4000, "a reused pid must not be touched");
    leantune_boost::unthrottle(&again).expect("unthrottle");
    let _ = child.kill();
    let _ = child.wait();
    // Unthrottling a process that has exited is fine too.
    leantune_boost::unthrottle(&again).expect("exited process is a no-op");
    println!("ok");
}

#[cfg(not(windows))]
fn main() {}
