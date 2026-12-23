use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};

// Keep exact nanoseconds in each millisecond band. Only the band intersecting
// the 1% cutoff needs to be traversed frame duration by frame duration.
#[derive(Default)]
struct Band {
    count: u64,
    nanos: u64,
    fine: BTreeMap<u32, u64>,
}
#[derive(Default)]
struct Frames {
    count: u64,
    nanos: u64,
    bands: BTreeMap<u32, Band>,
}
impl Frames {
    fn add(&mut self, ns: u32, count: u64) {
        let duration = u64::from(ns) * count;
        self.count += count;
        self.nanos += duration;
        let band = self.bands.entry(ns / 1_000_000).or_default();
        band.count += count;
        band.nanos += duration;
        *band.fine.entry(ns).or_default() += count;
    }
    fn low(&self) -> f64 {
        let count = self.count.div_ceil(100);
        if count == 0 {
            return 0.;
        }
        let (mut needed, mut sum) = (count, 0u64);
        for band in self.bands.values().rev() {
            if needed >= band.count {
                needed -= band.count;
                sum += band.nanos;
            } else {
                for (&ns, &n) in band.fine.iter().rev() {
                    let used = n.min(needed);
                    sum += u64::from(ns) * used;
                    needed -= used;
                    if needed == 0 {
                        break;
                    }
                }
            }
            if needed == 0 {
                break;
            }
        }
        1e9 * count as f64 / sum as f64
    }
}
#[derive(Default)]
struct Second {
    t: u64,
    frames: BTreeMap<u32, u64>,
    count: u64,
    nanos: u64,
}
#[derive(Default)]
pub(super) struct RoundStats {
    frames: Frames,
    second: Option<Second>,
    recent: VecDeque<Second>,
    min: Option<(f64, u64)>,
    max: Option<(f64, u64)>,
    points: Vec<Value>,
    step: u64,
}
impl RoundStats {
    pub fn add(&mut self, t: u64, ns: u32) {
        if self.second.as_ref().is_some_and(|s| s.t != t) {
            self.flush();
        }
        let s = self.second.get_or_insert_with(|| Second {
            t,
            ..Second::default()
        });
        *s.frames.entry(ns).or_default() += 1;
        s.count += 1;
        s.nanos += u64::from(ns);
        self.frames.add(ns, 1);
    }
    pub fn flush(&mut self) {
        let Some(s) = self.second.take() else { return };
        let (Some((&fast, _)), Some((&slow, _))) =
            (s.frames.first_key_value(), s.frames.last_key_value()) else { return };
        if fast == 0 || s.count == 0 { return }
        let t = s.t;
        let ms = s.nanos as f64 / 1e6 / s.count as f64;
        let fps = 1000. / ms;
        if self.min.is_none_or(|(n, _)| fps < n) {
            self.min = Some((fps, t));
        }
        if self.max.is_none_or(|(n, _)| fps > n) {
            self.max = Some((fps, t));
        }
        let min = 1e9 / f64::from(slow);
        let max = 1e9 / f64::from(fast);
        self.recent.retain(|p| t.saturating_sub(p.t) < 3);
        self.recent.push_back(s);
        let mut tail = Frames::default();
        let count: u64 = self.recent.iter().map(|p| p.count).sum();
        for sample in self.recent.iter().rev() {
            for (&ns, &n) in &sample.frames {
                tail.add(ns, n);
            }
            if count < 100 {
                break;
            }
        }
        self.push_point(json!({"t":t,"end":t+1,"weight":1,"fps":fps,"ms":ms,"min":min,"max":max,"low":tail.low()}));
    }
    fn push_point(&mut self, point: Value) {
        self.step = self.step.max(1);
        if let Some(last) = self
            .points
            .last_mut()
            .filter(|p| p["weight"].as_u64().is_some_and(|n| n < self.step))
        {
            combine(last, &point);
        } else {
            self.points.push(point);
        }
        if self.points.len() > 1800 {
            let mut next = Vec::with_capacity(self.points.len().div_ceil(2));
            let mut old = self.points.drain(..);
            while let Some(mut a) = old.next() {
                if let Some(b) = old.next() {
                    combine(&mut a, &b);
                }
                next.push(a);
            }
            drop(old);
            self.points = next;
            self.step *= 2;
        }
    }
    pub fn active_seconds(&self) -> f64 {
        self.frames.nanos as f64 / 1e9
    }
    pub fn summary(&self) -> Value {
        let active = self.active_seconds();
        json!({"active":active,"avg":if active > 0. { self.frames.count as f64/active } else { 0. },
            "min":self.min.map_or(0.,|p|p.0),"minT":self.min.map(|p|p.1),
            "max":self.max.map_or(0.,|p|p.0),"maxT":self.max.map(|p|p.1),
            "low":self.frames.low(),"step":self.step.max(1)})
    }
    pub fn points(&self) -> &[Value] {
        &self.points
    }
}
fn combine(a: &mut Value, b: &Value) {
    let (Some(wa), Some(wb)) = (a["weight"].as_u64(), b["weight"].as_u64()) else { return };
    let Some(total) = wa.checked_add(wb).filter(|&w| w > 0) else { return };
    for key in ["fps", "ms", "low", "min", "max"] {
        let (Some(x), Some(y)) = (a[key].as_f64(), b[key].as_f64()) else { continue };
        a[key] = json!(match key {
            "fps" | "ms" => (x * wa as f64 + y * wb as f64) / total as f64,
            "max" => x.max(y),
            _ => x.min(y),
        });
    }
    a["end"] = b["end"].clone();
    a["weight"] = json!(total);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slow_frames_match_original_window_and_cutoff() {
        let mut r = RoundStats::default();
        for _ in 0..99 {
            r.add(0, 10_000_000);
        }
        r.add(0, 40_500_000);
        for _ in 0..99 {
            r.add(1, 10_000_000);
        }
        r.add(1, 40_100_000);
        r.flush();
        let pts = r.points();
        assert!((pts[0]["low"].as_f64().unwrap() - 1000. / 40.5).abs() < 1e-9);
        assert!((pts[1]["low"].as_f64().unwrap() - 1000. / 40.3).abs() < 1e-9);
        assert_eq!(pts[0]["max"], 100.);
        assert_eq!(r.summary()["minT"], 0);
        assert_eq!(r.summary()["maxT"], 1);
        r.add(8, 20_000_000);
        r.flush();
        assert_eq!(r.points()[2]["low"], 50.);
    }
    #[test]
    fn long_round_preserves_extremes_and_time_bounds() {
        let mut r = RoundStats::default();
        for t in 0..3605 {
            r.add(t, if t == 1 { 80_000_000 } else { 10_000_000 });
        }
        r.flush();
        assert!(r.points().len() <= 1800);
        assert_eq!(r.summary()["step"], 4);
        assert_eq!(r.summary()["minT"], 1);
        assert_eq!(r.points()[0]["min"], 12.5);
        assert_eq!(r.points()[0]["low"], 12.5);
        assert_eq!(r.points().last().unwrap()["end"], 3605);
    }
}
