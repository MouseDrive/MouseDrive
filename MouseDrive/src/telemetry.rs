#![deny(unsafe_code)]

use std::collections::VecDeque;

use crate::logic::BrakePhase;

pub(crate) const FASTEST_RATE_HZ: usize = 2000;
const KEEP_S: usize = 30;
pub const KEEP_MS: f64 = KEEP_S as f64 * 1000.0;
pub const DEFAULT_CAPACITY: usize = FASTEST_RATE_HZ * KEEP_S;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Marker {
    #[default]
    None,
    CaptureOn,
    CaptureOff,
    ProfileChanged,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub seq: u64,
    pub t_ms: f64,
    pub counts_x: i32,
    pub steering_raw: f32,
    pub speed_kmh: Option<f32>,
    pub steering_gain: f32,
    pub steering_out: f32,
    pub throttle_pressed: bool,
    pub throttle_target: f32,
    pub throttle_out: f32,
    pub brake_pressed: bool,
    pub brake_floor: f32,
    pub brake_out: f32,
    pub clutch_out: f32,
    pub handbrake_out: f32,
    pub brake_phase: BrakePhase,
    pub capture: bool,
    pub marker: Marker,
}

impl Default for Sample {
    fn default() -> Self {
        Self {
            seq: 0,
            t_ms: 0.0,
            counts_x: 0,
            steering_raw: 0.0,
            speed_kmh: None,
            steering_gain: 1.0,
            steering_out: 0.0,
            throttle_pressed: false,
            throttle_target: 0.0,
            throttle_out: 0.0,
            brake_pressed: false,
            brake_floor: 0.0,
            brake_out: 0.0,
            clutch_out: 0.0,
            handbrake_out: 0.0,
            brake_phase: BrakePhase::Idle,
            capture: false,
            marker: Marker::None,
        }
    }
}

pub struct TelemetryRing {
    buf: Vec<Sample>,
    next: usize,
    len: usize,
    next_seq: u64,
}

impl TelemetryRing {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: vec![Sample::default(); capacity.max(1)],
            next: 0,
            len: 0,
            next_seq: 0,
        }
    }

    pub fn capacity(&self) -> usize {
        self.buf.len()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn push(&mut self, sample: Sample) -> u64 {
        let seq = self.next_seq;
        self.buf[self.next] = Sample { seq, ..sample };
        self.next = (self.next + 1) % self.buf.len();
        self.len = (self.len + 1).min(self.buf.len());
        self.next_seq += 1;
        seq
    }

    pub fn latest_seq(&self) -> Option<u64> {
        self.next_seq.checked_sub(1).filter(|_| self.len > 0)
    }

    pub fn copy_since(&self, after: Option<u64>, out: &mut Vec<Sample>) -> u64 {
        let (left, right, lost) = self.pending(after);
        out.extend_from_slice(left);
        out.extend_from_slice(right);
        lost
    }

    pub fn append_monitor(&self, after: Option<u64>, out: &mut VecDeque<Sample>) -> u64 {
        let (mut left, mut right, lost) = self.pending(after);
        // A slow poll rate can leave minutes of data in a full ring.
        if after.is_none()
            && let Some(last) = right.last().or_else(|| left.last())
        {
            let oldest = last.t_ms - KEEP_MS;
            left = &left[left.partition_point(|s| s.t_ms < oldest)..];
            right = &right[right.partition_point(|s| s.t_ms < oldest)..];
            // The next frame appends before trimming. Leave a second of slack
            // so opening a full monitor does not immediately double its buffer.
            out.reserve_exact(left.len() + right.len() + FASTEST_RATE_HZ);
        } else {
            out.reserve(left.len() + right.len());
        }
        out.extend(left);
        out.extend(right);
        lost
    }

    fn pending(&self, after: Option<u64>) -> (&[Sample], &[Sample], u64) {
        let cap = self.buf.len();
        let oldest_idx = (self.next + cap - self.len) % cap;
        let oldest_seq = self.next_seq - self.len as u64;
        let (skip, lost) = match after {
            None => (0, 0),
            Some(seq) => {
                let wanted = seq.saturating_add(1);
                let skip = wanted.saturating_sub(oldest_seq).min(self.len as u64) as usize;
                (skip, oldest_seq.saturating_sub(wanted))
            }
        };
        let start = (oldest_idx + skip) % cap;
        let count = self.len - skip;
        let first = count.min(cap - start);
        (
            &self.buf[start..start + first],
            &self.buf[..count - first],
            lost,
        )
    }
}

pub fn decimate_min_max(
    samples: &[Sample],
    t0: f64,
    t1: f64,
    columns: usize,
    value: impl Fn(&Sample) -> f32,
) -> Vec<Option<(f32, f32)>> {
    let mut out = vec![None; columns];
    if columns == 0 || t1 <= t0 {
        return out;
    }
    let scale = columns as f64 / (t1 - t0);
    for s in samples.iter().filter(|s| s.t_ms >= t0 && s.t_ms <= t1) {
        let col = (((s.t_ms - t0) * scale) as usize).min(columns - 1);
        let v = value(s);
        out[col] = Some(match out[col] {
            None => (v, v),
            Some((lo, hi)) => (lo.min(v), hi.max(v)),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_copies_keep_sequence_order_and_count_only_overwritten_rows() {
        for capacity in [1, 2, 7, 40] {
            let mut ring = TelemetryRing::with_capacity(capacity);
            for count in 0..=capacity * 3 {
                let oldest = count.saturating_sub(capacity);
                for after in [None, Some(0), Some(count as u64 / 2), Some(u64::MAX)] {
                    let wanted = after.map_or(oldest, |seq| seq.saturating_add(1) as usize);
                    let first = oldest.max(wanted);
                    let mut all = Vec::new();
                    let lost = ring.copy_since(after, &mut all);
                    assert_eq!(lost, oldest.saturating_sub(wanted) as u64);
                    assert!(all.iter().map(|s| s.seq as usize).eq(first..count));
                    let mut recent = VecDeque::new();
                    assert_eq!(ring.append_monitor(after, &mut recent), lost);
                    let start = if after.is_none() {
                        first.max(count.saturating_sub(31))
                    } else {
                        first
                    };
                    assert!(recent.iter().map(|s| s.seq as usize).eq(start..count));
                }
                ring.push(Sample {
                    t_ms: count as f64 * 1000.,
                    ..Default::default()
                });
            }
        }
    }
}
