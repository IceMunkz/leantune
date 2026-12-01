//! Network checks and fixes.
//!
//! - [`adapters`]: active connections with link speed, addresses, gateway, DNS.
//! - [`ping_many`]: latency, jitter and loss to several hosts at once.
//! - [`bufferbloat`]: latency while the line is idle, downloading and
//!   uploading (Cloudflare's public speed-test servers).
//! - [`dns_benchmark`]: how fast each public DNS resolver answers, from here.
//! - [`get_dns`] / [`set_dns`] / [`flush_dns`]: per-adapter DNS servers.
//! - [`set_game_qos`]: DSCP 46 QoS policies for game executables.
//! - [`health`]: RSS / filter-driver / live DPC checks ([`rss_probe`],
//!   [`live_sample`], [`set_binding`]).
//!
//! The maths and packet building are pure and tested here; the system calls
//! are in `win.rs`.

use std::net::{IpAddr, Ipv4Addr};

use serde::{Deserialize, Serialize};

pub mod health;
#[cfg(windows)]
mod win;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdapterKind {
    Ethernet,
    WiFi,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Adapter {
    /// "{GUID}" as Windows names the interface.
    pub id: String,
    pub name: String,
    pub description: String,
    pub kind: AdapterKind,
    /// Bits per second (the slower of send and receive).
    pub link_speed_bps: u64,
    pub ipv4: Vec<String>,
    /// Global IPv6 addresses only.
    pub ipv6: Vec<String>,
    pub gateways: Vec<String>,
    pub dns_servers: Vec<String>,
}

impl Adapter {
    pub fn has_ipv6(&self) -> bool {
        !self.ipv6.is_empty()
    }
}

/// Latency to one host, in milliseconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PingStats {
    pub host: String,
    pub sent: u32,
    pub received: u32,
    pub min_ms: Option<f64>,
    pub avg_ms: Option<f64>,
    pub max_ms: Option<f64>,
    /// Mean difference between consecutive replies.
    pub jitter_ms: Option<f64>,
    pub loss_pct: f64,
}

/// `samples`: one entry per probe, `None` = no reply.
pub fn ping_stats(host: &str, samples: &[Option<f64>]) -> PingStats {
    let ok: Vec<f64> = samples.iter().flatten().copied().collect();
    let sent = samples.len() as u32;
    let received = ok.len() as u32;
    let jitter = (ok.len() >= 2).then(|| {
        ok.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>() / (ok.len() - 1) as f64
    });
    PingStats {
        host: host.to_string(),
        sent,
        received,
        min_ms: ok.iter().copied().reduce(f64::min),
        avg_ms: (!ok.is_empty()).then(|| ok.iter().sum::<f64>() / ok.len() as f64),
        max_ms: ok.iter().copied().reduce(f64::max),
        jitter_ms: jitter,
        loss_pct: if sent == 0 { 0.0 } else { 100.0 * f64::from(sent - received) / f64::from(sent) },
    }
}

pub fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    Some(if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 })
}

// ---- bufferbloat -----------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BloatPhase {
    /// Median latency during the phase.
    pub latency_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub loss_pct: f64,
    /// Measured throughput (download or upload); `None` for idle.
    pub mbps: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BloatResult {
    pub idle: BloatPhase,
    pub download: BloatPhase,
    pub upload: BloatPhase,
    /// A+ to F, from the largest latency increase under load.
    pub grade: String,
    /// Bytes downloaded and uploaded in total.
    pub data_bytes: u64,
}

/// Waveform-style grade from the latency increase under load.
pub fn bloat_grade(increase_ms: f64) -> &'static str {
    match increase_ms {
        x if x < 5.0 => "A+",
        x if x < 30.0 => "A",
        x if x < 60.0 => "B",
        x if x < 200.0 => "C",
        x if x < 400.0 => "D",
        _ => "F",
    }
}

// ---- DNS -------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DnsProvider {
    pub id: &'static str,
    pub name: &'static str,
    pub v4: [&'static str; 2],
    pub v6: [&'static str; 2],
    pub note: &'static str,
}

/// Public resolvers without filtering or ads, with a published privacy policy.
pub const PROVIDERS: &[DnsProvider] = &[
    DnsProvider {
        id: "cloudflare",
        name: "Cloudflare",
        v4: ["1.1.1.1", "1.0.0.1"],
        v6: ["2606:4700:4700::1111", "2606:4700:4700::1001"],
        note: "Fast almost everywhere; deletes query logs within 25 hours.",
    },
    DnsProvider {
        id: "google",
        name: "Google Public DNS",
        v4: ["8.8.8.8", "8.8.4.4"],
        v6: ["2001:4860:4860::8888", "2001:4860:4860::8844"],
        note: "Very reliable; keeps some logs longer.",
    },
    DnsProvider {
        id: "quad9",
        name: "Quad9",
        v4: ["9.9.9.9", "149.112.112.112"],
        v6: ["2620:fe::fe", "2620:fe::9"],
        note: "Non-profit; blocks known malware domains.",
    },
    DnsProvider {
        id: "opendns",
        name: "OpenDNS",
        v4: ["208.67.222.222", "208.67.220.220"],
        v6: ["2620:119:35::35", "2620:119:53::53"],
        note: "Cisco; long-running and stable.",
    },
];

pub fn provider(id: &str) -> Option<&'static DnsProvider> {
    PROVIDERS.iter().find(|p| p.id == id)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DnsResult {
    /// Provider id, or "current" for the DNS your adapter uses now.
    pub id: String,
    pub name: String,
    pub server: String,
    /// Median time for popular names (usually cached by the resolver).
    pub cached_ms: Option<f64>,
    /// Median time for names the resolver has to look up (never cached).
    pub uncached_ms: Option<f64>,
    pub failures: u32,
    pub queries: u32,
}

impl DnsResult {
    /// Ranking score: mostly cached speed, partly uncached; failures hurt.
    pub fn score(&self) -> f64 {
        let c = self.cached_ms.unwrap_or(1000.0);
        let u = self.uncached_ms.unwrap_or(1000.0);
        let fail = if self.queries == 0 { 1.0 } else { f64::from(self.failures) / f64::from(self.queries) };
        0.7 * c + 0.3 * u + 500.0 * fail
    }
}

/// Popular names: resolvers nearly always have them cached.
pub const CACHED_NAMES: &[&str] = &[
    "google.com", "youtube.com", "microsoft.com", "cloudflare.com", "amazon.com", "wikipedia.org",
    "steampowered.com", "discord.com", "twitch.tv", "reddit.com",
];

/// A DNS query (A record, recursion desired) for `name`.
pub fn dns_query(id: u16, name: &str) -> Vec<u8> {
    let mut q = Vec::with_capacity(18 + name.len());
    q.extend_from_slice(&id.to_be_bytes());
    q.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.trim_end_matches('.').split('.') {
        let l = label.len().min(63);
        q.push(l as u8);
        q.extend_from_slice(&label.as_bytes()[..l]);
    }
    q.extend_from_slice(&[0, 0, 1, 0, 1]);
    q
}

/// True if `resp` is a response to query `id` (any answer code: a "no such
/// name" answer is still an answer).
pub fn dns_response_ok(resp: &[u8], id: u16) -> bool {
    resp.len() >= 12 && resp[0..2] == id.to_be_bytes() && resp[2] & 0x80 != 0
}

// ---- helpers ---------------------------------------------------------------

/// "{6B29FC40-CA47-1067-B31D-00DD010662DA}" -> its 128-bit value.
pub fn parse_guid(s: &str) -> Option<u128> {
    let hex: String = s.trim_matches(|c| c == '{' || c == '}').chars().filter(|&c| c != '-').collect();
    (hex.len() == 32).then(|| u128::from_str_radix(&hex, 16).ok()).flatten()
}

/// Exe names that are safe to put in a PowerShell single-quoted string.
pub fn valid_exe(name: &str) -> bool {
    let n = name.trim();
    n.len() <= 120
        && n.to_lowercase().ends_with(".exe")
        && n.len() > 4
        && n.chars().all(|c| c.is_ascii_alphanumeric() || " ._-()+".contains(c))
}

/// Policy names Leantune owns.
pub const QOS_PREFIX: &str = "Leantune ";

/// PowerShell that replaces every Leantune QoS policy with one per exe.
pub fn qos_script(exes: &[String]) -> String {
    let mut s = String::from(
        "$ErrorActionPreference='Stop'; \
         Get-NetQosPolicy -PolicyStore localhost -ErrorAction SilentlyContinue | \
         Where-Object { $_.Name -like 'Leantune *' } | Remove-NetQosPolicy -PolicyStore localhost -Confirm:$false; ",
    );
    for e in exes.iter().filter(|e| valid_exe(e)) {
        s.push_str(&format!(
            "New-NetQosPolicy -Name '{QOS_PREFIX}{e}' -AppPathNameMatchCondition '{e}' -DSCPAction 46 \
             -NetworkProfile All -IPProtocolMatchCondition Both -PolicyStore localhost | Out-Null; "
        ));
    }
    s
}

pub fn is_private(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00,
    }
}

/// Internet hosts used by the connection test.
pub const INTERNET_HOSTS: &[(&str, Ipv4Addr)] = &[
    ("Cloudflare (1.1.1.1)", Ipv4Addr::new(1, 1, 1, 1)),
    ("Google (8.8.8.8)", Ipv4Addr::new(8, 8, 8, 8)),
];

#[cfg(windows)]
pub use win::{
    adapters, bufferbloat, bufferbloat_for, dns_benchmark, flush_dns, get_dns, https_get, live_sample, ping_many, qos_policies, rss_probe,
    set_binding, set_dns, set_game_qos,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_maths() {
        let s = ping_stats("x", &[Some(10.0), None, Some(14.0), Some(12.0)]);
        assert_eq!((s.sent, s.received), (4, 3));
        assert_eq!(s.min_ms, Some(10.0));
        assert_eq!(s.max_ms, Some(14.0));
        assert!((s.avg_ms.unwrap() - 12.0).abs() < 1e-9);
        assert!((s.jitter_ms.unwrap() - 3.0).abs() < 1e-9);
        assert!((s.loss_pct - 25.0).abs() < 1e-9);
        let none = ping_stats("y", &[None, None]);
        assert_eq!(none.avg_ms, None);
        assert_eq!(none.loss_pct, 100.0);
    }

    #[test]
    fn medians() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), Some(2.5));
    }

    #[test]
    fn grades() {
        assert_eq!(bloat_grade(2.0), "A+");
        assert_eq!(bloat_grade(29.9), "A");
        assert_eq!(bloat_grade(45.0), "B");
        assert_eq!(bloat_grade(150.0), "C");
        assert_eq!(bloat_grade(300.0), "D");
        assert_eq!(bloat_grade(900.0), "F");
    }

    #[test]
    fn dns_packets() {
        let q = dns_query(0xBEEF, "ab.c.");
        assert_eq!(&q[..4], &[0xBE, 0xEF, 0x01, 0x00]);
        assert_eq!(&q[12..], &[2, b'a', b'b', 1, b'c', 0, 0, 1, 0, 1]);
        let mut resp = q.clone();
        resp[2] |= 0x80;
        assert!(dns_response_ok(&resp, 0xBEEF));
        assert!(!dns_response_ok(&q, 0xBEEF), "a query is not a response");
        assert!(!dns_response_ok(&resp, 0x1234));
    }

    #[test]
    fn dns_scores_prefer_fast_and_reliable() {
        let r = |c, u, f| DnsResult { id: "x".into(), name: "x".into(), server: "x".into(), cached_ms: c, uncached_ms: u, failures: f, queries: 10 };
        assert!(r(Some(5.0), Some(30.0), 0).score() < r(Some(15.0), Some(30.0), 0).score());
        assert!(r(Some(5.0), Some(30.0), 3).score() > r(Some(15.0), Some(30.0), 0).score());
        assert!(r(None, None, 10).score() > r(Some(200.0), Some(400.0), 0).score());
    }

    #[test]
    fn guids() {
        assert_eq!(
            parse_guid("{6B29FC40-CA47-1067-B31D-00DD010662DA}"),
            Some(0x6B29FC40_CA47_1067_B31D_00DD010662DA)
        );
        assert_eq!(parse_guid("nope"), None);
    }

    #[test]
    fn qos_scripts_only_take_safe_names() {
        assert!(valid_exe("cs2.exe"));
        assert!(valid_exe("Rocket League (x64).exe"));
        assert!(!valid_exe("evil'; Remove-Item C:\\ -Recurse; '.exe"));
        assert!(!valid_exe("notanexe"));
        let s = qos_script(&["cs2.exe".into(), "bad';x.exe".into()]);
        assert!(s.contains("-Name 'Leantune cs2.exe' -AppPathNameMatchCondition 'cs2.exe' -DSCPAction 46"));
        assert!(!s.contains("bad"));
        assert!(s.contains("Remove-NetQosPolicy"));
    }

    #[test]
    fn providers_are_complete() {
        for p in PROVIDERS {
            for a in p.v4 {
                assert!(a.parse::<Ipv4Addr>().is_ok(), "{a}");
            }
            for a in p.v6 {
                assert!(a.parse::<std::net::Ipv6Addr>().is_ok(), "{a}");
            }
        }
        assert!(provider("quad9").is_some());
    }
}
