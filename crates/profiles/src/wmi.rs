//! WMI process trace subscriptions (`Win32_ProcessStartTrace` /
//! `Win32_ProcessStopTrace`). These need an elevated process.
//!
//! Each subscription runs on its own MTA thread using a semisynchronous
//! notification query. The thread sleeps inside `IEnumWbemClassObject::Next`
//! until an event arrives; the wait times out every few seconds only so the
//! thread can notice a stop request, which costs no measurable CPU.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::Duration;

use crate::watcher::Msg;

/// How long `Next` waits before re-checking the stop flag.
const WAIT_MS: i32 = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trace {
    Start,
    Stop,
}

impl Trace {
    fn class(self) -> &'static str {
        match self {
            Trace::Start => "Win32_ProcessStartTrace",
            Trace::Stop => "Win32_ProcessStopTrace",
        }
    }
}

/// Start one subscription thread. Returns once the subscription is confirmed
/// working (or failed), within `ready_timeout`.
pub fn spawn(
    trace: Trace,
    tx: Sender<Msg>,
    stop: Arc<AtomicBool>,
    ready_timeout: Duration,
) -> anyhow::Result<()> {
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
    std::thread::Builder::new()
        .name(format!("leantune-wmi-{}", trace.class()))
        .stack_size(256 * 1024)
        .spawn(move || imp::run(trace, tx, stop, ready_tx))?;
    match ready_rx.recv_timeout(ready_timeout) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => anyhow::bail!("{} subscription failed: {e}", trace.class()),
        Err(_) => anyhow::bail!("{} subscription timed out", trace.class()),
    }
}

/// Whether a stop flag was raised.
fn stopping(stop: &AtomicBool) -> bool {
    stop.load(Ordering::SeqCst)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::{BSTR, HRESULT, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CoUninitialize,
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
        RPC_C_IMP_LEVEL_IMPERSONATE,
    };
    use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
    use windows::Win32::System::Variant::{VariantClear, VariantToUInt32, VARIANT, VT_BSTR};
    use windows::Win32::System::Wmi::{
        IEnumWbemClassObject, IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator,
        WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_S_TIMEDOUT,
    };

    struct ComGuard;
    impl Drop for ComGuard {
        fn drop(&mut self) {
            // SAFETY: paired with a successful CoInitializeEx on this thread.
            unsafe { CoUninitialize() };
        }
    }

    fn blanket<P: windows::core::Param<windows::core::IUnknown>>(
        proxy: P,
    ) -> windows::core::Result<()> {
        // SAFETY: `proxy` is a live COM proxy; arguments are documented defaults.
        unsafe {
            CoSetProxyBlanket(
                proxy,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )
        }
    }

    fn subscribe(trace: Trace) -> windows::core::Result<IEnumWbemClassObject> {
        // SAFETY: standard WMI client setup on an MTA thread.
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let services: IWbemServices = locator.ConnectServer(
                &BSTR::from("ROOT\\CIMV2"),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )?;
            blanket(&services)?;
            let query = format!("SELECT ProcessID, ProcessName FROM {}", trace.class());
            let events = services.ExecNotificationQuery(
                &BSTR::from("WQL"),
                &BSTR::from(query.as_str()),
                WBEM_FLAG_RETURN_IMMEDIATELY | WBEM_FLAG_FORWARD_ONLY,
                None,
            )?;
            // Best effort; local enumerators usually work without it.
            let _ = blanket(&events);
            Ok(events)
        }
    }

    enum NextResult {
        Event(IWbemClassObject),
        Timeout,
        Failed(HRESULT),
    }

    fn next(events: &IEnumWbemClassObject, timeout_ms: i32) -> NextResult {
        let mut objs: [Option<IWbemClassObject>; 1] = [None];
        let mut returned = 0u32;
        // SAFETY: one-element output slice and a valid count pointer.
        let hr = unsafe { events.Next(timeout_ms, &mut objs, &mut returned) };
        if returned == 1 {
            if let Some(obj) = objs[0].take() {
                return NextResult::Event(obj);
            }
        }
        if hr == HRESULT(WBEM_S_TIMEDOUT.0) {
            NextResult::Timeout
        } else if hr.is_err() {
            NextResult::Failed(hr)
        } else {
            // S_FALSE with nothing returned: the event source went away.
            NextResult::Failed(hr)
        }
    }

    fn get_variant(obj: &IWbemClassObject, name: &str) -> Option<VARIANT> {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let mut v = VARIANT::default();
        // SAFETY: NUL-terminated name, valid VARIANT out pointer.
        unsafe { obj.Get(PCWSTR(wide.as_ptr()), 0, &mut v, None, None) }.ok()?;
        Some(v)
    }

    fn read_event(obj: &IWbemClassObject) -> Option<(u32, String)> {
        let mut pid_v = get_variant(obj, "ProcessID")?;
        // SAFETY: `pid_v` is an initialized VARIANT from WMI.
        let pid = unsafe { VariantToUInt32(&pid_v) }.ok();
        // SAFETY: clears what WMI allocated.
        let _ = unsafe { VariantClear(&mut pid_v) };
        let mut name = String::new();
        if let Some(mut v) = get_variant(obj, "ProcessName") {
            // SAFETY: only read `bstrVal` when the tag says it is a BSTR.
            unsafe {
                if v.Anonymous.Anonymous.vt == VT_BSTR {
                    name = v.Anonymous.Anonymous.Anonymous.bstrVal.to_string();
                }
                let _ = VariantClear(&mut v);
            }
        }
        Some((pid?, name))
    }

    pub fn run(
        trace: Trace,
        tx: Sender<Msg>,
        stop: Arc<AtomicBool>,
        ready: Sender<Result<(), String>>,
    ) {
        // SAFETY: initializes COM for this thread only.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_err() {
            let _ = ready.send(Err(format!("CoInitializeEx: {}", windows::core::Error::from(hr))));
            return;
        }
        let _com = ComGuard;

        let events = match subscribe(trace) {
            Ok(e) => e,
            Err(e) => {
                let _ = ready.send(Err(e.to_string()));
                return;
            }
        };
        // With WBEM_FLAG_RETURN_IMMEDIATELY, errors such as access denied
        // show up on the first Next. Probe once before reporting success.
        let mut pending = None;
        match next(&events, 200) {
            NextResult::Event(obj) => pending = Some(obj),
            NextResult::Timeout => {}
            NextResult::Failed(hr) => {
                let _ = ready.send(Err(windows::core::Error::from(hr).to_string()));
                return;
            }
        }
        let _ = ready.send(Ok(()));
        log::info!("WMI {} subscription active", trace.class());

        loop {
            let obj = match pending.take() {
                Some(o) => o,
                None => {
                    if stopping(&stop) {
                        break;
                    }
                    match next(&events, WAIT_MS) {
                        NextResult::Event(o) => o,
                        NextResult::Timeout => continue,
                        NextResult::Failed(hr) => {
                            if !stopping(&stop) {
                                let _ = tx.send(Msg::SourceFailed(format!(
                                    "{}: {}",
                                    trace.class(),
                                    windows::core::Error::from(hr)
                                )));
                            }
                            break;
                        }
                    }
                }
            };
            if stopping(&stop) {
                break;
            }
            let Some((pid, name)) = read_event(&obj) else {
                continue;
            };
            let msg = match trace {
                Trace::Start => Msg::ProcessStarted { pid, exe: name },
                Trace::Stop => Msg::ProcessExited { pid },
            };
            if tx.send(msg).is_err() {
                break; // watcher is gone
            }
        }
        drop(events);
        log::debug!("WMI {} subscription stopped", trace.class());
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn run(
        _trace: Trace,
        _tx: Sender<Msg>,
        _stop: Arc<AtomicBool>,
        ready: Sender<Result<(), String>>,
    ) {
        let _ = ready.send(Err("WMI is only available on Windows".into()));
    }
}
