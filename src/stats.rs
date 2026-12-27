//! 帧时间统计。

use std::time::Duration;

#[derive(Default)]
pub struct Samples(Vec<f32>);

impl Samples {
    pub fn push(&mut self, value: Duration) {
        self.0.push(value.as_secs_f32() * 1000.);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// 第 `p` 百分位（0 到 100），毫秒。
    pub fn percentile(&self, p: f32) -> f32 {
        let mut sorted = self.0.clone();
        sorted.sort_by(f32::total_cmp);
        let last = sorted.len().saturating_sub(1);
        let at = (p / 100. * last as f32).round() as usize;
        sorted.get(at).copied().unwrap_or(0.)
    }

    /// 超过 `limit` 毫秒的占比，0 到 1。
    pub fn share_over(&self, limit: f32) -> f32 {
        if self.0.is_empty() {
            return 0.;
        }
        self.0.iter().filter(|v| **v > limit).count() as f32 / self.0.len() as f32
    }

    pub fn summary(&self) -> String {
        format!(
            "p50 {:.2}  p95 {:.2}  p99 {:.2}  最大 {:.2} ms",
            self.percentile(50.),
            self.percentile(95.),
            self.percentile(99.),
            self.percentile(100.)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_and_share() {
        let mut s = Samples::default();
        assert_eq!(s.percentile(50.), 0.);
        for ms in 1..=101 {
            s.push(Duration::from_millis(ms));
        }
        assert_eq!(s.percentile(50.).round(), 51.);
        assert_eq!(s.percentile(100.).round(), 101.);
        assert!((s.share_over(91.5) - 10. / 101.).abs() < 1e-3);
    }
}
