//! Native calls: adapters (IP Helper), ICMP ping, per-interface DNS, WinHTTP
//! load for the bufferbloat test, and the NetQos cmdlets for game QoS.

use std::ffi::c_void;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{bail, Context};
use windows::core::GUID;
use windows::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
    IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::Networking::WinSock::SOCKET_ADDRESS;

use crate::{
    bloat_grade, dns_query, dns_response_ok, median, parse_guid, ping_stats, Adapter, AdapterKind, BloatPhase,
    BloatResult, DnsResult, PingStats, CACHED_NAMES, PROVIDERS,
};

#[link(name = "iphlpapi", kind = "raw-dylib")]
extern "system" {
    fn IcmpCreateFile() -> isize;
    fn IcmpCloseHandle(h: isize) -> i32;
    fn IcmpSendEcho(
        h: isize,
        dest: u32,
        data: *const c_void,
        size: u16,
        options: *const c_void,
        reply: *mut c_void,
        reply_size: u32,
        timeout: u32,
    ) -> u32;
    fn GetInterfaceDnsSettings(iface: GUID, settings: *mut DnsSettings) -> u32;
    fn SetInterfaceDnsSettings(iface: GUID, settings: *const DnsSettings) -> u32;
    fn FreeInterfaceDnsSettings(settings: *mut DnsSettings);
}

#[link(name = "dnsapi", kind = "raw-dylib")]
extern "system" {
    fn DnsFlushResolverCache() -> i32;
}

#[link(name = "winhttp", kind = "raw-dylib")]
extern "system" {
    fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> *mut c_void;
    fn WinHttpConnect(session: *mut c_void, server: *const u16, port: u16, reserved: u32) -> *mut c_void;
    fn WinHttpOpenRequest(
        connect: *mut c_void,
        verb: *const u16,
        object: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept: *const *const u16,
        flags: u32,
    ) -> *mut c_void;
    fn WinHttpSendRequest(
        req: *mut c_void,
        headers: *const u16,
        headers_len: u32,
        optional: *const c_void,
        optional_len: u32,
        total_len: u32,
        ctx: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(req: *mut c_void, reserved: *mut c_void) -> i32;
    fn WinHttpReadData(req: *mut c_void, buf: *mut c_void, len: u32, read: *mut u32) -> i32;
    fn WinHttpWriteData(req: *mut c_void, buf: *const c_void, len: u32, written: *mut u32) -> i32;
    fn WinHttpSetTimeouts(h: *mut c_void, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpCloseHandle(h: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(req: *mut c_void, level: u32, name: *const u16, buf: *mut c_void, len: *mut u32, index: *mut u32) -> i32;
}

/// DNS_INTERFACE_SETTINGS (version 1).
#[repr(C)]
struct DnsSettings {
    version: u32,
    flags: u64,
    domain: *mut u16,
    name_server: *mut u16,
    search_list: *mut u16,
    registration_enabled: u32,
    register_adapter_name: u32,
    enable_llmnr: u32,
    query_adapter_name: u32,
    profile_name_server: *mut u16,
}

impl Default for DnsSettings {
    fn default() -> Self {
        DnsSettings {
            version: 1,
            flags: 0,
            domain: std::ptr::null_mut(),
            name_server: std::ptr::null_mut(),
            search_list: std::ptr::null_mut(),
            registration_enabled: 0,
            register_adapter_name: 0,
            enable_llmnr: 0,
            query_adapter_name: 0,
            profile_name_server: std::ptr::null_mut(),
        }
    }
}

const DNS_SETTING_IPV6: u64 = 0x1;
const DNS_SETTING_NAMESERVER: u64 = 0x2;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// # Safety
/// `p` is null or a NUL-terminated UTF-16 string.
unsafe fn from_wide(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    // SAFETY: NUL-terminated per the contract.
    while unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    // SAFETY: `n` units were just read.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) })
}

fn sockaddr_ip(a: &SOCKET_ADDRESS) -> Option<std::net::IpAddr> {
    if a.lpSockaddr.is_null() {
        return None;
    }
    // SAFETY: lpSockaddr points to iSockaddrLength bytes owned by the adapter list.
    let bytes = unsafe { std::slice::from_raw_parts(a.lpSockaddr as *const u8, a.iSockaddrLength.max(0) as usize) };
    let family = u16::from_le_bytes([*bytes.first()?, *bytes.get(1)?]);
    match family {
        2 if bytes.len() >= 8 => Some(Ipv4Addr::new(bytes[4], bytes[5], bytes[6], bytes[7]).into()),
        23 if bytes.len() >= 24 => {
            let mut o = [0u8; 16];
            o.copy_from_slice(&bytes[8..24]);
            Some(Ipv6Addr::from(o).into())
        }
        _ => None,
    }
}

/// Connected adapters that have a gateway (i.e. reach beyond this PC).
pub fn adapters() -> anyhow::Result<Vec<Adapter>> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut size: u32 = 32 * 1024;
    let mut buf: Vec<u64>;
    loop {
        buf = vec![0u64; (size as usize).div_ceil(8)];
        // SAFETY: `buf` holds `size` bytes, 8-byte aligned.
        let rc = unsafe {
            GetAdaptersAddresses(0, flags, None, Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()), &mut size)
        };
        match rc {
            0 => break,
            111 => continue, // ERROR_BUFFER_OVERFLOW: `size` now holds what's needed
            232 => return Ok(Vec::new()), // ERROR_NO_DATA
            e => bail!("GetAdaptersAddresses failed ({e})"),
        }
    }
    let mut out = Vec::new();
    let mut p = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    // SAFETY: a linked list inside `buf`, valid while `buf` lives.
    unsafe {
        while !p.is_null() {
            let a = &*p;
            p = a.Next;
            if a.OperStatus.0 != 1 || matches!(a.IfType, 24 | 131) {
                continue; // not up, loopback, tunnel
            }
            let mut gateways = Vec::new();
            let mut g = a.FirstGatewayAddress;
            while !g.is_null() {
                if let Some(ip) = sockaddr_ip(&(*g).Address) {
                    gateways.push(ip.to_string());
                }
                g = (*g).Next;
            }
            if gateways.is_empty() {
                continue;
            }
            let (mut ipv4, mut ipv6) = (Vec::new(), Vec::new());
            let mut u = a.FirstUnicastAddress;
            while !u.is_null() {
                match sockaddr_ip(&(*u).Address) {
                    Some(std::net::IpAddr::V4(v4)) => ipv4.push(v4.to_string()),
                    Some(std::net::IpAddr::V6(v6)) if (v6.segments()[0] & 0xe000) == 0x2000 => ipv6.push(v6.to_string()),
                    _ => {}
                }
                u = (*u).Next;
            }
            let mut dns_servers = Vec::new();
            let mut d = a.FirstDnsServerAddress;
            while !d.is_null() {
                if let Some(ip) = sockaddr_ip(&(*d).Address) {
                    dns_servers.push(ip.to_string());
                }
                d = (*d).Next;
            }
            let id = a.AdapterName.to_string().unwrap_or_default();
            out.push(Adapter {
                id,
                name: from_wide(a.FriendlyName.0),
                description: from_wide(a.Description.0),
                kind: match a.IfType {
                    6 => AdapterKind::Ethernet,
                    71 => AdapterKind::WiFi,
                    _ => AdapterKind::Other,
                },
                link_speed_bps: a.TransmitLinkSpeed.min(a.ReceiveLinkSpeed),
                ipv4,
                ipv6,
                gateways,
                dns_servers,
            });
        }
    }
    Ok(out)
}

// ---- ping ------------------------------------------------------------------

struct Icmp(isize);
impl Icmp {
    fn open() -> Option<Icmp> {
        // SAFETY: plain call.
        let h = unsafe { IcmpCreateFile() };
        (h != -1 && h != 0).then_some(Icmp(h))
    }
    /// Round trip in ms, or `None` on timeout / error.
    fn echo(&self, dest: Ipv4Addr, timeout_ms: u32) -> Option<f64> {
        let data = [0x4Cu8; 32];
        let mut reply = [0u64; 32];
        let t = Instant::now();
        // SAFETY: valid handle, request and reply buffers of the stated sizes.
        let n = unsafe {
            IcmpSendEcho(
                self.0,
                u32::from_ne_bytes(dest.octets()),
                data.as_ptr().cast(),
                data.len() as u16,
                std::ptr::null(),
                reply.as_mut_ptr().cast(),
                std::mem::size_of_val(&reply) as u32,
                timeout_ms,
            )
        };
        let elapsed = t.elapsed().as_secs_f64() * 1000.0;
        // ICMP_ECHO_REPLY: Address (u32), Status (u32), RoundTripTime (u32).
        let status = (reply[0] >> 32) as u32;
        (n > 0 && status == 0).then_some(elapsed)
    }
}
impl Drop for Icmp {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        unsafe { IcmpCloseHandle(self.0) };
    }
}

/// Ping every target at the same time, `count` times each, `interval` apart.
pub fn ping_many(targets: &[(String, Ipv4Addr)], count: u32, interval: Duration) -> Vec<PingStats> {
    let handles: Vec<_> = targets
        .iter()
        .cloned()
        .map(|(label, ip)| {
            std::thread::spawn(move || {
                let Some(icmp) = Icmp::open() else {
                    return ping_stats(&label, &vec![None; count as usize]);
                };
                let mut samples = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    let t = Instant::now();
                    samples.push(icmp.echo(ip, 1000));
                    if let Some(rest) = interval.checked_sub(t.elapsed()) {
                        std::thread::sleep(rest);
                    }
                }
                ping_stats(&label, &samples)
            })
        })
        .collect();
    handles.into_iter().filter_map(|h| h.join().ok()).collect()
}

// ---- DNS -------------------------------------------------------------------

fn seed() -> u64 {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9);
    t ^ (std::process::id() as u64) << 32
}

fn next(x: &mut u64) -> u64 {
    *x ^= *x << 13;
    *x ^= *x >> 7;
    *x ^= *x << 17;
    *x
}

/// One query; time in ms or `None` (timeout, error, wrong answer).
fn query_once(sock: &UdpSocket, server: SocketAddr, name: &str, id: u16) -> Option<f64> {
    let q = dns_query(id, name);
    let t = Instant::now();
    sock.send_to(&q, server).ok()?;
    let mut buf = [0u8; 1500];
    while t.elapsed() < Duration::from_millis(1500) {
        match sock.recv_from(&mut buf) {
            Ok((n, from)) if from == server && dns_response_ok(&buf[..n], id) => {
                return Some(t.elapsed().as_secs_f64() * 1000.0)
            }
            Ok(_) => continue,
            Err(_) => return None,
        }
    }
    None
}

fn bench_server(id: String, name: String, server: Ipv4Addr) -> DnsResult {
    let mut r = DnsResult { id, name, server: server.to_string(), cached_ms: None, uncached_ms: None, failures: 0, queries: 0 };
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else {
        return r;
    };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(1500)));
    let addr = SocketAddr::from((server, 53));
    let mut rng = seed() ^ u64::from(u32::from(server));
    // Warm-up so the first timing doesn't include ARP / route setup.
    let _ = query_once(&sock, addr, "example.com", next(&mut rng) as u16);
    let (mut cached, mut uncached) = (Vec::new(), Vec::new());
    for name in CACHED_NAMES {
        r.queries += 1;
        match query_once(&sock, addr, name, next(&mut rng) as u16) {
            Some(ms) => cached.push(ms),
            None => r.failures += 1,
        }
    }
    // Random names the resolver can't have cached (Wikipedia answers any
    // subdomain), so it has to ask Wikipedia's servers.
    for _ in 0..5 {
        r.queries += 1;
        let name = format!("lt{:012x}.wikipedia.org", next(&mut rng) & 0xFFFF_FFFF_FFFF);
        match query_once(&sock, addr, &name, next(&mut rng) as u16) {
            Some(ms) => uncached.push(ms),
            None => r.failures += 1,
        }
    }
    r.cached_ms = median(&cached);
    r.uncached_ms = median(&uncached);
    r
}

/// Benchmark `current` (the DNS servers your adapters use now) and every
/// provider's primary server, in parallel. Sorted fastest first.
pub fn dns_benchmark(current: &[String]) -> Vec<DnsResult> {
    let mut jobs: Vec<(String, String, Ipv4Addr)> = Vec::new();
    for s in current {
        if let Ok(ip) = s.parse::<Ipv4Addr>() {
            if !jobs.iter().any(|(_, _, j)| *j == ip) {
                let label = match PROVIDERS.iter().find(|p| p.v4.contains(&s.as_str())) {
                    Some(p) => format!("{} (current)", p.name),
                    None if ip.is_private() => "Current (your router)".to_string(),
                    None => "Current (your ISP or network)".to_string(),
                };
                jobs.push(("current".into(), label, ip));
            }
        }
    }
    for p in PROVIDERS {
        let ip: Ipv4Addr = p.v4[0].parse().expect("valid provider address");
        if !jobs.iter().any(|(_, _, j)| *j == ip) {
            jobs.push((p.id.into(), p.name.into(), ip));
        }
    }
    let handles: Vec<_> = jobs
        .into_iter()
        .map(|(id, name, ip)| std::thread::spawn(move || bench_server(id, name, ip)))
        .collect();
    let mut out: Vec<DnsResult> = handles.into_iter().filter_map(|h| h.join().ok()).collect();
    out.sort_by(|a, b| a.score().total_cmp(&b.score()));
    out
}

fn adapter_guid(adapter_id: &str) -> anyhow::Result<GUID> {
    parse_guid(adapter_id).map(GUID::from_u128).context("not an adapter id")
}

/// The adapter's manually set DNS servers, IPv4 and IPv6 ("" = automatic).
pub fn get_dns(adapter_id: &str) -> anyhow::Result<(String, String)> {
    let guid = adapter_guid(adapter_id)?;
    let read = |flags: u64| -> anyhow::Result<String> {
        let mut s = DnsSettings { flags, ..Default::default() };
        // SAFETY: `s` is a version-1 DNS_INTERFACE_SETTINGS; freed below.
        let rc = unsafe { GetInterfaceDnsSettings(guid, &mut s) };
        if rc != 0 {
            bail!("reading DNS settings failed ({rc})");
        }
        // SAFETY: NameServer is NUL-terminated or null.
        let v = unsafe { from_wide(s.name_server) };
        // SAFETY: allocated by GetInterfaceDnsSettings.
        unsafe { FreeInterfaceDnsSettings(&mut s) };
        Ok(v)
    };
    Ok((read(0)?, read(DNS_SETTING_IPV6)?))
}

/// Set the adapter's DNS servers ("a,b"; "" = back to automatic). `v6`
/// `None` leaves IPv6 DNS as it is.
pub fn set_dns(adapter_id: &str, v4: &str, v6: Option<&str>) -> anyhow::Result<()> {
    let guid = adapter_guid(adapter_id)?;
    let write = |flags: u64, servers: &str| -> anyhow::Result<()> {
        let mut w = wide(servers);
        let s = DnsSettings { flags: flags | DNS_SETTING_NAMESERVER, name_server: w.as_mut_ptr(), ..Default::default() };
        // SAFETY: `s` and the string it points to live for the call.
        let rc = unsafe { SetInterfaceDnsSettings(guid, &s) };
        if rc != 0 {
            bail!("setting DNS failed ({rc}){}", if rc == 5 { ": needs administrator rights" } else { "" });
        }
        Ok(())
    };
    write(0, v4)?;
    if let Some(v6) = v6 {
        write(DNS_SETTING_IPV6, v6)?;
    }
    let _ = flush_dns();
    Ok(())
}

pub fn flush_dns() -> anyhow::Result<()> {
    // SAFETY: plain call.
    if unsafe { DnsFlushResolverCache() } == 0 {
        bail!("flushing the DNS cache failed");
    }
    Ok(())
}

// ---- bufferbloat -----------------------------------------------------------

const SPEED_HOST: &str = "speed.cloudflare.com";
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const ACCESS_AUTOMATIC_PROXY: u32 = 4;

struct H(*mut c_void);
impl Drop for H {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a WinHTTP handle we own.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}
// SAFETY: WinHTTP handles may be used from any thread; each worker owns its own.
unsafe impl Send for H {}

fn connect() -> Option<(H, H)> {
    let agent = wide("Leantune");
    let host = wide(SPEED_HOST);
    // SAFETY: valid NUL-terminated strings; handles owned by H.
    unsafe {
        let s = H(WinHttpOpen(agent.as_ptr(), ACCESS_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0));
        if s.0.is_null() {
            return None;
        }
        WinHttpSetTimeouts(s.0, 5000, 5000, 10_000, 10_000);
        let c = H(WinHttpConnect(s.0, host.as_ptr(), 443, 0));
        (!c.0.is_null()).then_some((s, c))
    }
}

fn request(c: &H, verb: &str, path: &str) -> Option<H> {
    let verb = wide(verb);
    let path = wide(path);
    // SAFETY: valid strings; the handle is owned by H.
    let r = H(unsafe {
        WinHttpOpenRequest(c.0, verb.as_ptr(), path.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), WINHTTP_FLAG_SECURE)
    });
    (!r.0.is_null()).then_some(r)
}

fn download_until(deadline: Instant, bytes: &AtomicU64) {
    let Some((_s, c)) = connect() else { return };
    let mut buf = vec![0u8; 64 * 1024];
    while Instant::now() < deadline {
        let Some(r) = request(&c, "GET", "/__down?bytes=25000000") else { return };
        // SAFETY: valid request handle; no headers or body.
        unsafe {
            if WinHttpSendRequest(r.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) == 0
                || WinHttpReceiveResponse(r.0, std::ptr::null_mut()) == 0
            {
                return;
            }
            loop {
                if Instant::now() >= deadline {
                    return;
                }
                let mut n = 0u32;
                if WinHttpReadData(r.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 || n == 0 {
                    break;
                }
                bytes.fetch_add(u64::from(n), Ordering::Relaxed);
            }
        }
    }
}

fn upload_until(deadline: Instant, bytes: &AtomicU64) {
    let Some((_s, c)) = connect() else { return };
    let chunk = vec![0x55u8; 64 * 1024];
    const BODY: u32 = 10_000_000;
    while Instant::now() < deadline {
        let Some(r) = request(&c, "POST", "/__up") else { return };
        // SAFETY: valid request handle; we write exactly BODY bytes (or abort by closing).
        unsafe {
            if WinHttpSendRequest(r.0, std::ptr::null(), 0, std::ptr::null(), 0, BODY, 0) == 0 {
                return;
            }
            let mut sent = 0u32;
            while sent < BODY {
                if Instant::now() >= deadline {
                    return;
                }
                let len = (BODY - sent).min(chunk.len() as u32);
                let mut n = 0u32;
                if WinHttpWriteData(r.0, chunk.as_ptr().cast(), len, &mut n) == 0 || n == 0 {
                    return;
                }
                sent += n;
                bytes.fetch_add(u64::from(n), Ordering::Relaxed);
            }
            WinHttpReceiveResponse(r.0, std::ptr::null_mut());
        }
    }
}

/// `GET https://<host><path>` and return the body (at most `max_bytes`).
/// Fails on a non-200 status. Uses the system proxy settings.
pub fn https_get(host: &str, path: &str, max_bytes: usize) -> anyhow::Result<Vec<u8>> {
    const QUERY_STATUS_CODE: u32 = 19;
    const QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
    let agent = wide("Leantune");
    let h = wide(host);
    // SAFETY: valid NUL-terminated strings; every handle is owned by H.
    unsafe {
        let s = H(WinHttpOpen(agent.as_ptr(), ACCESS_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0));
        if s.0.is_null() {
            bail!("couldn't start an internet connection");
        }
        WinHttpSetTimeouts(s.0, 10_000, 10_000, 15_000, 15_000);
        let c = H(WinHttpConnect(s.0, h.as_ptr(), 443, 0));
        if c.0.is_null() {
            bail!("couldn't connect to {host}");
        }
        let r = request(&c, "GET", path).context("couldn't create the request")?;
        if WinHttpSendRequest(r.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(r.0, std::ptr::null_mut()) == 0
        {
            bail!("couldn't reach {host} (are you online?)");
        }
        let mut status = 0u32;
        let mut len = 4u32;
        WinHttpQueryHeaders(r.0, QUERY_STATUS_CODE | QUERY_FLAG_NUMBER, std::ptr::null(), (&mut status as *mut u32).cast(), &mut len, std::ptr::null_mut());
        if status != 200 {
            bail!("{host} answered with HTTP {status}");
        }
        let mut body = Vec::new();
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            let mut n = 0u32;
            if WinHttpReadData(r.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                bail!("the download from {host} broke off");
            }
            if n == 0 {
                break;
            }
            body.extend_from_slice(&buf[..n as usize]);
            if body.len() > max_bytes {
                bail!("{host} sent more data than expected");
            }
        }
        Ok(body)
    }
}

/// Ping replies with the time each was sent.
type Samples = Arc<Mutex<Vec<(Instant, Option<f64>)>>>;

fn phase(samples: &[(Instant, Option<f64>)], from: Instant, to: Instant, mbps: Option<f64>) -> BloatPhase {
    let window: Vec<Option<f64>> = samples.iter().filter(|(t, _)| *t >= from && *t < to).map(|(_, v)| *v).collect();
    let stats = ping_stats("", &window);
    let ok: Vec<f64> = window.iter().flatten().copied().collect();
    BloatPhase { latency_ms: median(&ok), jitter_ms: stats.jitter_ms, loss_pct: stats.loss_pct, mbps }
}

/// About 22 seconds: 4 s idle, 9 s downloading, 9 s uploading, pinging
/// 1.1.1.1 every 100 ms throughout. The first second of each loaded phase
/// is ignored while the connection ramps up.
pub fn bufferbloat() -> anyhow::Result<BloatResult> {
    bufferbloat_for(Duration::from_secs(4), Duration::from_secs(9))
}

/// [`bufferbloat`] with custom phase lengths (shorter for quick checks).
pub fn bufferbloat_for(idle_for: Duration, load_for: Duration) -> anyhow::Result<BloatResult> {
    let target = Ipv4Addr::new(1, 1, 1, 1);
    let icmp = Icmp::open().context("can't send pings")?;
    if icmp.echo(target, 1000).is_none() && icmp.echo(target, 1000).is_none() {
        bail!("1.1.1.1 doesn't answer pings from here");
    }
    drop(icmp);
    let samples: Samples = Arc::default();
    let stop = Arc::new(AtomicBool::new(false));
    let pinger = {
        let (samples, stop) = (samples.clone(), stop.clone());
        std::thread::spawn(move || {
            let Some(icmp) = Icmp::open() else { return };
            while !stop.load(Ordering::Relaxed) {
                let t = Instant::now();
                let v = icmp.echo(target, 1000);
                samples.lock().unwrap_or_else(|e| e.into_inner()).push((t, v));
                if let Some(rest) = Duration::from_millis(100).checked_sub(t.elapsed()) {
                    std::thread::sleep(rest);
                }
            }
        })
    };

    let t0 = Instant::now();
    std::thread::sleep(idle_for);
    let t_down = Instant::now();
    let down_bytes = Arc::new(AtomicU64::new(0));
    let deadline = t_down + load_for;
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let b = down_bytes.clone();
            std::thread::spawn(move || download_until(deadline, &b))
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
    let down_secs = t_down.elapsed().as_secs_f64();

    let t_up = Instant::now();
    let up_bytes = Arc::new(AtomicU64::new(0));
    let deadline = t_up + load_for;
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let b = up_bytes.clone();
            std::thread::spawn(move || upload_until(deadline, &b))
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
    let up_secs = t_up.elapsed().as_secs_f64();
    let t_end = Instant::now();
    stop.store(true, Ordering::Relaxed);
    let _ = pinger.join();

    let down = down_bytes.load(Ordering::Relaxed);
    let up = up_bytes.load(Ordering::Relaxed);
    if down == 0 {
        bail!("couldn't reach {SPEED_HOST} to load the connection");
    }
    let s = samples.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let ramp = Duration::from_secs(1);
    let mbps = |b: u64, secs: f64| (secs > 0.0).then_some(b as f64 * 8.0 / secs / 1_000_000.0);
    let idle = phase(&s, t0, t_down, None);
    let download = phase(&s, t_down + ramp, t_up, mbps(down, down_secs));
    let upload = phase(&s, t_up + ramp, t_end, if up > 0 { mbps(up, up_secs) } else { None });
    let base = idle.latency_ms.unwrap_or(0.0);
    let worst = download.latency_ms.unwrap_or(base).max(upload.latency_ms.unwrap_or(base));
    Ok(BloatResult {
        grade: bloat_grade(worst - base).to_string(),
        idle,
        download,
        upload,
        data_bytes: down + up,
    })
}

// ---- QoS -------------------------------------------------------------------

fn powershell(script: &str) -> anyhow::Result<String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let exe = format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe");
    let out = std::process::Command::new(exe)
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("starting PowerShell")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("{}", err.lines().find(|l| !l.trim().is_empty()).unwrap_or("PowerShell failed").trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Replace Leantune's QoS policies with one per exe (DSCP 46). An empty
/// list removes them all.
pub fn set_game_qos(exes: &[String]) -> anyhow::Result<()> {
    powershell(&crate::qos_script(exes)).map(|_| ())
}

/// Exe names that currently have a Leantune QoS policy.
pub fn qos_policies() -> anyhow::Result<Vec<String>> {
    let out = powershell(
        "Get-NetQosPolicy -PolicyStore localhost -ErrorAction SilentlyContinue | \
         Where-Object { $_.Name -like 'Leantune *' } | ForEach-Object { $_.AppPathNameMatchCondition }",
    )?;
    Ok(out.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect())
}

// ---- RSS, filters and live driver load -------------------------------------

/// RSS state and enabled bindings of every connected physical adapter.
/// Runtime RSS fields read as empty without administrator rights
/// (`readable = false`).
pub fn rss_probe() -> anyhow::Result<Vec<crate::health::RssProbe>> {
    let out = powershell(
        r#"$ErrorActionPreference = 'SilentlyContinue'
$list = foreach ($a in @(Get-NetAdapter -Physical | Where-Object { $_.Status -eq 'Up' })) {
  $r = Get-NetAdapterRss -Name $a.Name
  $procs = @()
  if ($r -and $r.IndirectionTable) { $procs = @($r.IndirectionTable | ForEach-Object { [int]$_.ProcessorNumber } | Sort-Object -Unique) }
  $b = @(Get-NetAdapterBinding -Name $a.Name | Where-Object { $_.Enabled } | ForEach-Object { [pscustomobject]@{ component_id = [string]$_.ComponentID; display_name = [string]$_.DisplayName } })
  [pscustomobject]@{
    name = [string]$a.Name
    description = [string]$a.InterfaceDescription
    wifi = [bool]($a.NdisPhysicalMedium -eq 9 -or $a.NdisPhysicalMedium -eq 1)
    rss_supported = [bool]$r
    rss_enabled = [bool]($r -and $r.Enabled)
    readable = [bool]($r -and $null -ne $r.MaxProcessors)
    base_processor = if ($r -and $null -ne $r.BaseProcessorNumber) { [int]$r.BaseProcessorNumber } else { $null }
    queues = if ($r -and $r.NumberOfReceiveQueues) { [int]$r.NumberOfReceiveQueues } else { $null }
    processors = $procs
    bindings = $b
  }
}
ConvertTo-Json -InputObject @($list) -Depth 4 -Compress"#,
    )?;
    let text = out.trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(text).context("reading the RSS state")
}

/// Sample per-core DPC/interrupt time and per-core network DPCs for
/// `duration` (WMI raw performance classes: the same on every Windows
/// language, unlike `Get-Counter` paths).
pub fn live_sample(duration: Duration) -> anyhow::Result<crate::health::LiveSample> {
    let ms = duration.as_millis().clamp(500, 10_000);
    let out = powershell(&format!(
        r#"$ErrorActionPreference = 'Stop'
function Get-RawSample {{
  $c = @(Get-CimInstance Win32_PerfRawData_PerfOS_Processor | Where-Object {{ $_.Name -ne '_Total' }} | ForEach-Object {{ [pscustomobject]@{{ name = [string]$_.Name; dpc = [uint64]$_.PercentDPCTime; interrupt = [uint64]$_.PercentInterruptTime; ts = [uint64]$_.Timestamp_Sys100NS }} }})
  $n = @(Get-CimInstance Win32_PerfRawData_Counters_PerProcessorNetworkInterfaceCardActivity -ErrorAction SilentlyContinue | ForEach-Object {{ [pscustomobject]@{{ name = [string]$_.Name; dpcs = [uint64]$_.DPCsQueuedPersec; packets = [uint64]$_.ReceivedPacketsPersec; ts = [uint64]$_.Timestamp_Sys100NS; freq = [uint64]$_.Frequency_Sys100NS }} }})
  [pscustomobject]@{{ cpus = $c; nics = $n }}
}}
$a = Get-RawSample
Start-Sleep -Milliseconds {ms}
$b = Get-RawSample
ConvertTo-Json -InputObject ([pscustomobject]@{{ before = $a; after = $b }}) -Depth 4 -Compress"#
    ))?;
    #[derive(serde::Deserialize)]
    struct Pair {
        before: crate::health::RawSample,
        after: crate::health::RawSample,
    }
    let p: Pair = serde_json::from_str(out.trim()).context("reading the performance counters")?;
    Ok(crate::health::live_from_raw(&p.before, &p.after))
}

/// Turn one binding (protocol or filter) on or off for one adapter.
pub fn set_binding(adapter: &str, component_id: &str, enabled: bool) -> anyhow::Result<()> {
    use crate::health::{ps_quote, valid_binding_arg};
    if !valid_binding_arg(adapter) || !valid_binding_arg(component_id) {
        bail!("invalid adapter or component name");
    }
    let verb = if enabled { "Enable" } else { "Disable" };
    powershell(&format!(
        "$ErrorActionPreference='Stop'; {verb}-NetAdapterBinding -Name {} -ComponentID {} -Confirm:$false",
        ps_quote(adapter),
        ps_quote(component_id)
    ))
    .map(|_| ())
}
