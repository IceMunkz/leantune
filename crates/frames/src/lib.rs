//! FPS check: measure how smoothly a game really runs, so a tweak or Boost
//! can be judged by numbers from this PC instead of by a marketing claim.
//!
//! Windows logs an event each time a program hands a finished frame to
//! DirectX (`Present`). `win.rs` listens to those events with Event Tracing
//! for Windows (the same source PresentMon and CapFrameX use), in a
//! real-time session that only reads. This file turns the present times into
//! frame times and the usual numbers: average FPS, 1% and 0.1% lows,
//! stutters, and a comparison between two runs.
//!
//! Covered: DirectX 10, 11 and 12 (through DXGI) and DirectX 9. Vulkan and
//! OpenGL games that don't present through DXGI aren't seen.

use serde::{Deserialize, Serialize};

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{capture, is_running, probe};

/// One `Present` call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Present {
    pub pid: u32,
    /// The swap chain (or D3D9 device) it presented, so a program with
    /// several windows is measured on its main one.
    pub chain: u64,
    /// When it was called, in milliseconds on one monotonic clock.
    pub at_ms: f64,
    /// The sync interval it asked for: above 0 means V-Sync.
    pub sync_interval: i32,
    pub api: Api,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Api {
    /// DirectX 10, 11 or 12.
    Dxgi,
    D3d9,
}

/// A program that is drawing frames right now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    pub pid: u32,
    pub name: String,
    pub fps: f64,
    pub api: Api,
}

/// Why a capture ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ended {
    Finished,
    Cancelled,
    /// The program closed during the measurement.
    Exited,
}

/// The numbers for one measured run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameStats {
    pub frames: u32,
    pub seconds: f64,
    pub avg_fps: f64,
    /// 99% of frames came faster than this (1000 / 99th percentile frame time).
    pub low1_fps: f64,
    /// 99.9% of frames came faster than this.
    pub low01_fps: f64,
    pub median_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    /// Frames that took more than twice the median and at least 4 ms longer:
    /// the hitches you notice.
    pub stutters: u32,
    /// Most frames asked for V-Sync, so FPS is capped at the refresh rate.
    pub vsync: bool,
    /// Frame times in ms, at most `SAMPLE_POINTS` of them (the slowest frame
    /// of each slice, so spikes stay visible), for a chart.
    pub sample_ms: Vec<f32>,
}

pub const SAMPLE_POINTS: usize = 600;

/// Fewer frames than this is too little to say anything.
pub const MIN_FRAMES: usize = 30;

/// Frames of one program, from its busiest swap chain, in time order.
pub fn main_chain(presents: &[Present], pid: u32) -> Vec<Present> {
    let mut counts: Vec<(u64, usize)> = Vec::new();
    for p in presents.iter().filter(|p| p.pid == pid) {
        match counts.iter_mut().find(|(c, _)| *c == p.chain) {
            Some((_, n)) => *n += 1,
            None => counts.push((p.chain, 1)),
        }
    }
    let Some(&(chain, _)) = counts.iter().max_by_key(|(_, n)| *n) else {
        return Vec::new();
    };
    let mut v: Vec<Present> = presents.iter().filter(|p| p.pid == pid && p.chain == chain).copied().collect();
    v.sort_by(|a, b| a.at_ms.total_cmp(&b.at_ms));
    v
}

/// Value at percentile `q` (0..=1) of a sorted slice, nearest rank.
fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

fn fps(ms: f64) -> f64 {
    if ms > 0.0 {
        1000.0 / ms
    } else {
        0.0
    }
}

/// The numbers for one program's frames (already filtered to one chain and
/// sorted, as [`main_chain`] returns). `None` if there are too few frames.
pub fn analyze(frames: &[Present]) -> Option<FrameStats> {
    if frames.len() < MIN_FRAMES {
        return None;
    }
    let times: Vec<f64> = frames.windows(2).map(|w| (w[1].at_ms - w[0].at_ms).max(0.0)).collect();
    let total: f64 = times.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let mut sorted = times.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let median = percentile(&sorted, 0.5);
    let p99 = percentile(&sorted, 0.99);
    let p999 = percentile(&sorted, 0.999);
    let stutters = times.iter().filter(|&&t| t > median * 2.0 && t > median + 4.0).count() as u32;
    let vsync = frames.iter().filter(|p| p.sync_interval > 0).count() * 2 > frames.len();
    Some(FrameStats {
        frames: times.len() as u32,
        seconds: total / 1000.0,
        avg_fps: times.len() as f64 / (total / 1000.0),
        low1_fps: fps(p99),
        low01_fps: fps(p999),
        median_ms: median,
        p99_ms: p99,
        max_ms: *sorted.last().unwrap_or(&0.0),
        stutters,
        vsync,
        sample_ms: downsample(&times, SAMPLE_POINTS),
    })
}

/// At most `n` points: the largest value of each equal slice.
pub fn downsample(times: &[f64], n: usize) -> Vec<f32> {
    if times.len() <= n {
        return times.iter().map(|&t| t as f32).collect();
    }
    (0..n)
        .map(|i| {
            let a = i * times.len() / n;
            let b = ((i + 1) * times.len() / n).max(a + 1);
            times[a..b].iter().copied().fold(0.0, f64::max) as f32
        })
        .collect()
}

/// Frames per second of each program in a short probe, busiest first.
/// `name` maps a pid to its program name (`None` = gone or hidden).
pub fn rank(presents: &[Present], name: impl Fn(u32) -> Option<String>) -> Vec<Drawing> {
    let mut pids: Vec<u32> = presents.iter().map(|p| p.pid).collect();
    pids.sort_unstable();
    pids.dedup();
    let mut out: Vec<Drawing> = pids
        .into_iter()
        .filter_map(|pid| {
            let chain = main_chain(presents, pid);
            let (first, last) = (chain.first()?, chain.last()?);
            let span = last.at_ms - first.at_ms;
            if chain.len() < 3 || span <= 0.0 {
                return None;
            }
            Some(Drawing { pid, name: name(pid)?, fps: (chain.len() - 1) as f64 / (span / 1000.0), api: first.api })
        })
        .collect();
    out.sort_by(|a, b| b.fps.total_cmp(&a.fps));
    out
}

/// How run `b` compares with run `a`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    /// Percent change of average FPS from a to b.
    pub avg_pct: f64,
    pub low1_pct: f64,
    pub low01_pct: f64,
    pub stutters_delta: i64,
    pub verdict: Verdict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Better,
    Worse,
    /// One of average FPS and 1% lows got clearly better and the other
    /// clearly worse.
    Mixed,
    /// Within normal run-to-run variation.
    Same,
}

/// Changes smaller than this (in percent) are run-to-run noise: two runs of
/// the same scene on an untouched PC differ by about this much.
pub const NOISE_PCT: f64 = 3.0;

fn pct(a: f64, b: f64) -> f64 {
    if a > 0.0 {
        (b - a) / a * 100.0
    } else {
        0.0
    }
}

pub fn compare(a: &FrameStats, b: &FrameStats) -> Comparison {
    let avg_pct = pct(a.avg_fps, b.avg_fps);
    let low1_pct = pct(a.low1_fps, b.low1_fps);
    // 1% lows move more between runs than the average does, so they get a
    // wider noise band.
    let s = |v: f64, band: f64| if v > band { 1 } else if v < -band { -1 } else { 0 };
    let verdict = match (s(avg_pct, NOISE_PCT), s(low1_pct, NOISE_PCT * 2.0)) {
        (1, -1) | (-1, 1) => Verdict::Mixed,
        (a, l) if a + l > 0 => Verdict::Better,
        (a, l) if a + l < 0 => Verdict::Worse,
        _ => Verdict::Same,
    };
    Comparison {
        avg_pct,
        low1_pct,
        low01_pct: pct(a.low01_fps, b.low01_fps),
        stutters_delta: b.stutters as i64 - a.stutters as i64,
        verdict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(pid: u32, chain: u64, times: &[f64]) -> Vec<Present> {
        let mut at = 0.0;
        let mut v = vec![Present { pid, chain, at_ms: 0.0, sync_interval: 0, api: Api::Dxgi }];
        for &t in times {
            at += t;
            v.push(Present { pid, chain, at_ms: at, sync_interval: 0, api: Api::Dxgi });
        }
        v
    }

    #[test]
    fn steady_100_fps() {
        let s = analyze(&run(1, 1, &[10.0; 500])).unwrap();
        assert_eq!(s.frames, 500);
        assert!((s.avg_fps - 100.0).abs() < 1e-9);
        assert!((s.low1_fps - 100.0).abs() < 1e-9);
        assert_eq!(s.stutters, 0);
        assert!((s.seconds - 5.0).abs() < 1e-9);
    }

    #[test]
    fn lows_and_stutters() {
        // 1000 frames: 990 at 10 ms, 10 hitches at 50 ms.
        let mut t = vec![10.0; 1000];
        for i in 0..10 {
            t[i * 99] = 50.0;
        }
        let s = analyze(&run(1, 1, &t)).unwrap();
        assert_eq!(s.stutters, 10);
        // Exactly 1% of frames are slow, so the 99th percentile is still 10 ms
        // and the 99.9th is a hitch.
        assert!((s.low1_fps - 100.0).abs() < 1e-9);
        assert!((s.low01_fps - 20.0).abs() < 1e-9);
        assert!((s.max_ms - 50.0).abs() < 1e-9);
        // 1000 frames over 9.9 + 0.5 s.
        assert!((s.avg_fps - 1000.0 / 10.4).abs() < 1e-6);
    }

    #[test]
    fn too_few_frames() {
        assert!(analyze(&run(1, 1, &[10.0; 10])).is_none());
    }

    #[test]
    fn busiest_chain_and_order() {
        let mut all = run(7, 1, &[10.0; 50]);
        all.extend(run(7, 2, &[100.0; 5]));
        all.extend(run(8, 3, &[5.0; 80]));
        all.reverse();
        let main = main_chain(&all, 7);
        assert_eq!(main.len(), 51);
        assert!(main.iter().all(|p| p.chain == 1));
        assert!(main.windows(2).all(|w| w[0].at_ms <= w[1].at_ms));
    }

    #[test]
    fn ranks_by_fps() {
        let mut all = run(7, 1, &[10.0; 50]);
        all.extend(run(8, 3, &[5.0; 80]));
        all.extend(run(9, 4, &[5.0; 80]));
        let r = rank(&all, |pid| (pid != 9).then(|| format!("p{pid}")));
        assert_eq!(r.iter().map(|d| d.pid).collect::<Vec<_>>(), vec![8, 7]);
        assert!((r[0].fps - 200.0).abs() < 1e-9);
    }

    #[test]
    fn vsync_detected() {
        let mut f = run(1, 1, &[16.0; 100]);
        for p in &mut f {
            p.sync_interval = 1;
        }
        assert!(analyze(&f).unwrap().vsync);
    }

    #[test]
    fn downsample_keeps_spikes() {
        let mut t = vec![10.0; 6000];
        t[1234] = 80.0;
        let d = downsample(&t, 600);
        assert_eq!(d.len(), 600);
        assert_eq!(d.iter().filter(|&&v| v == 80.0).count(), 1);
    }

    #[test]
    fn verdicts() {
        let a = analyze(&run(1, 1, &[10.0; 500])).unwrap();
        let same = analyze(&run(1, 1, &[10.1; 500])).unwrap();
        let faster = analyze(&run(1, 1, &[9.0; 500])).unwrap();
        let slower = analyze(&run(1, 1, &[11.0; 500])).unwrap();
        assert_eq!(compare(&a, &same).verdict, Verdict::Same);
        let c = compare(&a, &faster);
        assert_eq!(c.verdict, Verdict::Better);
        assert!((c.avg_pct - (1000.0 / 9.0 - 100.0)).abs() < 1e-6);
        assert_eq!(compare(&a, &slower).verdict, Verdict::Worse);
    }

    #[test]
    fn mixed_result() {
        // Average up 5%, 1% lows down 10%: a trade-off, not a win or noise.
        let a = FrameStats { frames: 1, seconds: 1.0, avg_fps: 100.0, low1_fps: 70.0, low01_fps: 50.0, median_ms: 10.0, p99_ms: 14.0, max_ms: 20.0, stutters: 0, vsync: false, sample_ms: vec![] };
        let b = FrameStats { avg_fps: 105.0, low1_fps: 63.0, ..a.clone() };
        assert_eq!(compare(&a, &b).verdict, Verdict::Mixed);
        // Within noise on both: same.
        let c = FrameStats { avg_fps: 102.0, low1_fps: 68.0, ..a.clone() };
        assert_eq!(compare(&a, &c).verdict, Verdict::Same);
    }
}
