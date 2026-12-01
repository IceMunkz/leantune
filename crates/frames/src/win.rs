//! Present events through a real-time Event Tracing for Windows session.
//!
//! The session only listens: it enables the DXGI and D3D9 providers at
//! information level and records `Present_Start` events. It needs
//! administrator rights (or the Performance Log Users group). A session left
//! behind by a killed Leantune is stopped and replaced on the next start.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, ERROR_WMI_INSTANCE_NOT_FOUND, STILL_ACTIVE,
    WIN32_ERROR,
};
use windows::Win32::System::Diagnostics::Etw::{
    CloseTrace, ControlTraceW, EnableTraceEx2, OpenTraceW, ProcessTrace, StartTraceW, CONTROLTRACE_HANDLE,
    EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_HEADER_FLAG_32_BIT_HEADER, EVENT_RECORD, EVENT_TRACE_CONTROL_STOP,
    EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, PROCESSTRACE_HANDLE,
    PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME, WNODE_FLAG_TRACED_GUID,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

use crate::{Api, Drawing, Ended, Present};

const SESSION: &str = "Leantune FPS check";

/// Microsoft-Windows-DXGI. `Present_Start` = 42, `PresentMultiplaneOverlay_Start` = 55.
const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
const DXGI_PRESENT_IDS: &[u16] = &[42, 55];
/// Microsoft-Windows-D3D9. `Present_Start` = 1.
const D3D9: GUID = GUID::from_u128(0x783aca0a_790e_4d7f_8451_aa850511c6b9);
const D3D9_PRESENT_IDS: &[u16] = &[1];
const TRACE_LEVEL_INFORMATION: u8 = 4;

/// Stop collecting after this many events (about 3 hours at 240 FPS).
const MAX_EVENTS: usize = 3_000_000;

/// One capture at a time: there is a single session name.
static BUSY: Mutex<()> = Mutex::new(());

struct Collector {
    filter: Option<u32>,
    events: Mutex<Vec<Present>>,
}

unsafe extern "system" fn on_event(rec: *mut EVENT_RECORD) {
    // SAFETY: ETW passes a valid record for the duration of the callback, and
    // UserContext is the `Collector` that `trace` keeps alive until
    // ProcessTrace has returned.
    let rec = unsafe { &*rec };
    let col = unsafe { &*(rec.UserContext as *const Collector) };
    let h = &rec.EventHeader;
    let id = h.EventDescriptor.Id;
    let api = if h.ProviderId == DXGI && DXGI_PRESENT_IDS.contains(&id) {
        Api::Dxgi
    } else if h.ProviderId == D3D9 && D3D9_PRESENT_IDS.contains(&id) {
        Api::D3d9
    } else {
        return;
    };
    if col.filter.is_some_and(|pid| pid != h.ProcessId) {
        return;
    }
    // Payload: a pointer (swap chain or device), then Flags (u32) and, for
    // DXGI, SyncInterval (i32).
    let ptr_size = if h.Flags as u32 & EVENT_HEADER_FLAG_32_BIT_HEADER != 0 { 4 } else { 8 };
    let data: &[u8] = if rec.UserData.is_null() {
        &[]
    } else {
        // SAFETY: UserData points to UserDataLength bytes.
        unsafe { std::slice::from_raw_parts(rec.UserData as *const u8, rec.UserDataLength as usize) }
    };
    let chain = match ptr_size {
        4 if data.len() >= 4 => u32::from_le_bytes(data[0..4].try_into().unwrap()) as u64,
        8 if data.len() >= 8 => u64::from_le_bytes(data[0..8].try_into().unwrap()),
        _ => 0,
    };
    let sync_interval = match api {
        Api::Dxgi if data.len() >= ptr_size + 8 => {
            i32::from_le_bytes(data[ptr_size + 4..ptr_size + 8].try_into().unwrap())
        }
        _ => 0,
    };
    let p = Present { pid: h.ProcessId, chain, at_ms: h.TimeStamp as f64 / 10_000.0, sync_interval, api };
    let mut ev = col.events.lock().unwrap_or_else(|e| e.into_inner());
    if ev.len() < MAX_EVENTS {
        ev.push(p);
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// `EVENT_TRACE_PROPERTIES` followed by room for the session name, 8-byte aligned.
struct Props(Vec<u64>);

impl Props {
    fn new() -> Props {
        let name_bytes = (SESSION.len() + 1) * 2;
        let size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + name_bytes;
        let mut buf = vec![0u64; size.div_ceil(8)];
        // SAFETY: the buffer is zeroed, large enough and aligned for the struct.
        let p = unsafe { &mut *(buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES) };
        p.Wnode.BufferSize = (buf.len() * 8) as u32;
        p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        // 1 = timestamps from QueryPerformanceCounter.
        p.Wnode.ClientContext = 1;
        p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        p.BufferSize = 64;
        p.MinimumBuffers = 8;
        p.MaximumBuffers = 64;
        p.FlushTimer = 1;
        p.LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
        Props(buf)
    }
    fn ptr(&mut self) -> *mut EVENT_TRACE_PROPERTIES {
        self.0.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES
    }
}

fn stop_session() -> WIN32_ERROR {
    let name = wide(SESSION);
    let mut props = Props::new();
    // SAFETY: valid name and properties buffer.
    unsafe { ControlTraceW(CONTROLTRACE_HANDLE::default(), PCWSTR(name.as_ptr()), props.ptr(), EVENT_TRACE_CONTROL_STOP) }
}

/// Stops the session when dropped, so an error or panic never leaves it running.
struct Session;

impl Drop for Session {
    fn drop(&mut self) {
        let e = stop_session();
        if e != ERROR_SUCCESS && e != ERROR_WMI_INSTANCE_NOT_FOUND {
            eprintln!("{SESSION}: stopping the session failed ({})", e.0);
        }
    }
}

fn check(e: WIN32_ERROR, what: &str) -> Result<()> {
    if e == ERROR_SUCCESS {
        Ok(())
    } else if e == ERROR_ACCESS_DENIED {
        bail!("{what}: Windows only lets administrators measure frames (access denied)")
    } else {
        bail!("{what} failed: {}", windows::core::Error::from(e.to_hresult()).message())
    }
}

/// Stops the session and waits for the ProcessTrace thread when dropped, so
/// no callback can run after the collector it points to is freed (on every
/// path, errors and panics included).
struct Pump {
    session: Option<Session>,
    thread: Option<std::thread::JoinHandle<WIN32_ERROR>>,
}

impl Drop for Pump {
    fn drop(&mut self) {
        // Stopping the session flushes its buffers and ends ProcessTrace.
        drop(self.session.take());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Collect present events until `keep_going` returns false (checked every
/// 100 ms). `filter`: only this process.
fn trace(filter: Option<u32>, mut keep_going: impl FnMut() -> bool) -> Result<Vec<Present>> {
    let _one = BUSY.try_lock().map_err(|_| anyhow::anyhow!("another FPS measurement is already running"))?;

    let name = wide(SESSION);
    let mut handle = CONTROLTRACE_HANDLE::default();
    let mut props = Props::new();
    // SAFETY: valid out handle, name and properties buffer.
    let mut e = unsafe { StartTraceW(&mut handle, PCWSTR(name.as_ptr()), props.ptr()) };
    if e == ERROR_ALREADY_EXISTS {
        // Left behind by a Leantune that was killed mid-measurement.
        let _ = stop_session();
        props = Props::new();
        // SAFETY: as above.
        e = unsafe { StartTraceW(&mut handle, PCWSTR(name.as_ptr()), props.ptr()) };
    }
    check(e, "Starting the frame trace")?;
    let session = Session;

    // Declared before `pump`, so it is dropped after the pump thread is joined.
    let collector = Box::new(Collector { filter, events: Mutex::new(Vec::new()) });
    let mut logname = wide(SESSION);
    let mut logfile = EVENT_TRACE_LOGFILEW { LoggerName: PWSTR(logname.as_mut_ptr()), ..Default::default() };
    // Without PROCESS_TRACE_MODE_RAW_TIMESTAMP, ProcessTrace hands out event
    // times in 100 ns units whatever the session's clock (`on_event`).
    logfile.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
    logfile.Anonymous2.EventRecordCallback = Some(on_event);
    logfile.Context = &*collector as *const Collector as *mut c_void;
    // SAFETY: logfile and the name it points to live until CloseTrace below.
    let reader = unsafe { OpenTraceW(&mut logfile) };
    if reader.Value == u64::MAX {
        bail!("Opening the frame trace failed: {}", windows::core::Error::from_win32().message());
    }
    struct Reader(PROCESSTRACE_HANDLE);
    impl Drop for Reader {
        fn drop(&mut self) {
            // SAFETY: a handle from OpenTraceW, closed once, after the pump
            // thread has returned.
            unsafe {
                let _ = CloseTrace(self.0);
            }
        }
    }
    // Declared before `pump`: closed only after the thread is joined.
    let reader = Reader(reader);
    let raw = reader.0.Value;
    let mut pump = Pump { session: Some(session), thread: None };
    pump.thread = Some(std::thread::spawn(move || {
        // SAFETY: the handle stays open until this thread is joined.
        unsafe { ProcessTrace(&[PROCESSTRACE_HANDLE { Value: raw }], None, None) }
    }));

    for provider in [DXGI, D3D9] {
        // SAFETY: valid session handle and provider GUID.
        let e = unsafe {
            EnableTraceEx2(handle, &provider, EVENT_CONTROL_CODE_ENABLE_PROVIDER.0, TRACE_LEVEL_INFORMATION, u64::MAX, 0, 0, None)
        };
        // On error `pump` stops the session and joins the thread first.
        check(e, "Listening for frames")?;
    }

    while keep_going() {
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(pump);
    drop(reader);
    let events = std::mem::take(&mut *collector.events.lock().unwrap_or_else(|e| e.into_inner()));
    Ok(events)
}

/// Is this process still running?
pub fn is_running(pid: u32) -> bool {
    // SAFETY: plain handle query, closed below.
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code).is_ok();
        let _ = CloseHandle(h);
        ok && code == STILL_ACTIVE.0 as u32
    }
}

fn process_names() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    // SAFETY: snapshot handle used and closed here.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                out.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..len])));
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// Which programs are drawing frames, measured over `duration` (2 s is plenty).
pub fn probe(duration: Duration) -> Result<Vec<Drawing>> {
    let end = Instant::now() + duration;
    let events = trace(None, || Instant::now() < end)?;
    let names = process_names();
    Ok(crate::rank(&events, |pid| names.iter().find(|(p, _)| *p == pid).map(|(_, n)| n.clone())))
}

/// Measure one program for up to `duration`. Returns its frames (busiest
/// swap chain, in order) and why the capture ended.
pub fn capture(pid: u32, duration: Duration, cancel: &AtomicBool) -> Result<(Vec<Present>, Ended)> {
    let end = Instant::now() + duration;
    let mut why = Ended::Finished;
    let mut last_check = Instant::now();
    let events = trace(Some(pid), || {
        if cancel.load(Ordering::SeqCst) {
            why = Ended::Cancelled;
            return false;
        }
        if last_check.elapsed() >= Duration::from_millis(500) {
            last_check = Instant::now();
            if !is_running(pid) {
                why = Ended::Exited;
                return false;
            }
        }
        Instant::now() < end
    })?;
    Ok((crate::main_chain(&events, pid), why))
}
