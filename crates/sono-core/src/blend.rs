//! How one song should run into the next: listens to the end of the one and the start of the
//! other, and picks what suits them. The engine does the mixing (see `Engine::arm`).

/// Seconds at the end of one song and the start of the next that get listened to.
pub const LISTEN: f64 = 25.0;
/// The longest two songs play over each other.
const LONGEST: f64 = 8.0;
/// Seconds per step of the loudness curve.
const HOP: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The music runs on from one into the other, as on a live album.
    Gapless,
    /// The first song fades out by itself: the next comes in underneath.
    FadeOut,
    /// Same tempo: the beats line up while they overlap.
    Beats,
    /// The first song just ends: let it, and bring the next in on its last moment.
    Ending,
}

/// When and how the next song comes in. All in seconds of the songs themselves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub kind: Kind,
    /// Where in the playing song the next one starts.
    pub out_at: f64,
    /// Where the next song starts from (past any silence at its beginning).
    pub in_at: f64,
    /// How long both play.
    pub len: f64,
    /// How long the next song takes to reach full loudness.
    pub rise: f64,
    /// Leave the ending song at full loudness (it ends by itself).
    pub hold: bool,
}

impl Plan {
    /// Loudness of the ending song and of the new one, `t` seconds after the new one started.
    pub fn gains(&self, t: f64) -> (f32, f32) {
        use std::f64::consts::FRAC_PI_2;
        let part = |len: f64| if len <= 0.0 { 1.0 } else { (t / len).clamp(0.0, 1.0) };
        let out = if self.hold {
            // (only the last bit is smoothed, so it can't click)
            ((self.len - t) / 0.05).clamp(0.0, 1.0)
        } else {
            (part(self.len) * FRAC_PI_2).cos()
        };
        (out as f32, (part(self.rise) * FRAC_PI_2).sin() as f32)
    }
}

/// A stretch of a song boiled down to how loud it is, every `HOP` seconds.
struct Curve {
    rms: Vec<f32>,
    /// How loud its louder parts are.
    body: f32,
}

impl Curve {
    fn of(mono: &[f32], rate: u32) -> Curve {
        let hop = ((rate as f64 * HOP) as usize).max(1);
        let rms: Vec<f32> = mono.chunks(hop).map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt()).collect();
        let mut heard: Vec<f32> = rms.iter().copied().filter(|&r| r > 1e-3).collect();
        heard.sort_by(f32::total_cmp);
        let body = heard.get(heard.len() * 3 / 4).copied().unwrap_or(0.0);
        Curve { rms, body }
    }

    fn silence(&self) -> f32 {
        (self.body * 0.01).max(1e-3)
    }
    /// The first step with any sound, and the one after the last.
    fn sounding(&self) -> Option<(usize, usize)> {
        let q = self.silence();
        let first = self.rms.iter().position(|&r| r > q)?;
        let last = self.rms.iter().rposition(|&r| r > q)?;
        Some((first, last + 1))
    }

    /// The loudness around each step, over half a second, so gaps between beats don't count.
    fn smooth(&self) -> Vec<f32> {
        let half = (0.25 / HOP) as usize;
        let mut sums = vec![0.0f64];
        for &r in &self.rms {
            sums.push(sums.last().unwrap() + (r * r) as f64);
        }
        (0..self.rms.len())
            .map(|i| {
                let (a, z) = (i.saturating_sub(half), (i + half + 1).min(self.rms.len()));
                (((sums[z] - sums[a]) / (z - a) as f64).max(0.0) as f32).sqrt()
            })
            .collect()
    }

    /// How much louder each step gets than the one before: peaks on the beats.
    fn hits(&self, from: usize, to: usize) -> Vec<f32> {
        let floor = (self.body * 0.05).max(1e-4);
        let r = &self.rms[from..to];
        let mut h: Vec<f32> = (0..r.len()).map(|i| if i == 0 { 0.0 } else { ((r[i] + floor) / (r[i - 1] + floor)).ln().max(0.0) }).collect();
        let mean = h.iter().sum::<f32>() / h.len().max(1) as f32;
        h.iter_mut().for_each(|x| *x -= mean);
        h
    }
}

/// Steps from one beat to the next, if there's a clear, steady beat.
fn beat(hits: &[f32]) -> Option<f64> {
    let n = hits.len();
    if n < (8.0 / HOP) as usize {
        return None;
    }
    let at = |lag: usize| hits[lag..].iter().zip(hits).map(|(a, b)| a * b).sum::<f32>() / (n - lag) as f32;
    let whole = at(0);
    // (a held note wavers a little too; that is no beat)
    if whole <= 0.01 {
        return None;
    }
    // a beat rarely falls exactly on a step, so its neighbours count too
    let near = |lag: usize| at(lag - 1) + at(lag) + at(lag + 1);
    // 70 to 180 beats a minute
    let (lo, hi) = ((60.0 / 180.0 / HOP) as usize, (60.0 / 70.0 / HOP) as usize);
    let first = (lo..=hi).max_by(|&a, &b| near(a).total_cmp(&near(b)))?;
    if near(first) < 0.4 * whole {
        return None;
    }
    // the same beat, four later, pins its length down better
    let four = (first * 4 - 4..=first * 4 + 4).max_by(|&a, &b| near(a).total_cmp(&near(b)))?;
    (near(four) >= 0.3 * whole).then_some(four as f64 / 4.0)
}

/// Pick the transition. `tail` is the last `LISTEN` seconds of the playing song (`out_len`
/// seconds long), `head` the first ones of the next (`in_len` long), both mono at `rate`.
/// `album`: they follow each other on the same album.
pub fn plan(tail: &[f32], out_len: f64, head: &[f32], in_len: f64, rate: u32, album: bool) -> Plan {
    let straight = Plan { kind: Kind::Gapless, out_at: out_len, in_at: 0.0, len: 0.0, rise: 0.0, hold: true };
    let (out, inn) = (Curve::of(tail, rate), Curve::of(head, rate));
    let (Some((_, end)), Some((begin, _))) = (out.sounding(), inn.sounding()) else { return straight };
    let secs = |steps: usize| steps as f64 * HOP;
    // music that runs on from one song into the next, as on live albums and mixes: leave the
    // join alone. (Being on one album isn't enough: untagged songs share their folder's name)
    let edge = (0.15 / HOP) as usize;
    let sounds = |c: &Curve, part: &[f32]| part.iter().copied().fold(0.0, f32::max) > c.body * 0.2;
    if album && sounds(&out, &out.rms[out.rms.len().saturating_sub(edge)..]) && sounds(&inn, &inn.rms[..edge.min(inn.rms.len())]) {
        return straight;
    }
    // (seconds into the whole song, from steps into its tail)
    let in_song = |steps: f64| (out_len - tail.len() as f64 / rate as f64 + steps * HOP).clamp(0.0, out_len);
    // just before the first sound, so its attack isn't clipped
    let in_at = secs(begin.saturating_sub(2));
    let longest = LONGEST.min(out_len / 4.0).min(in_len / 4.0);

    // does it fade out by itself?
    let loud = out.smooth().iter().take(end).rposition(|&r| r > out.body * 0.35).unwrap_or(0);
    let fading = secs(end.saturating_sub(loud));
    if fading >= 1.5 {
        let len = fading.min(longest);
        return Plan { kind: Kind::FadeOut, out_at: in_song(loud as f64), in_at, len, rise: len.min(2.0), hold: false };
    }

    // the same steady beat in both?
    let span = (15.0 / HOP) as usize;
    let a = out.hits(end.saturating_sub(span), end);
    let b = inn.hits(begin, (begin + span).min(inn.rms.len()));
    if let (Some(pa), Some(pb)) = (beat(&a), beat(&b))
        && ((pa - pb) / pa).abs() < 0.012
        && pa * HOP * 8.0 <= longest
    {
        let len = (pa * 8.0).round() as usize;
        let slack = pa.ceil() as usize;
        if a.len() > len + slack && b.len() > len {
            // slide the start back by up to a beat, to where the hits fall on each other
            let fit = |lag: usize| {
                let from = a.len() - len - lag;
                (0..len).map(|i| a[from + i] * (b[i] + 0.5 * (b[i.saturating_sub(1)] + b[i + 1]))).sum::<f32>()
            };
            let lag = (0..slack).max_by(|&x, &y| fit(x).total_cmp(&fit(y))).unwrap_or(0);
            let out_at = in_song((end - len - lag) as f64);
            let len = secs(len);
            return Plan { kind: Kind::Beats, out_at, in_at: secs(begin), len, rise: len / 2.0, hold: false };
        }
    }

    // it just ends. A next song that starts softly can come in earlier, under it
    let soft = inn.smooth().iter().skip(begin).position(|&r| r > inn.body * 0.2).map_or(0.0, secs);
    let len = soft.clamp(0.6, 4.0).min(longest);
    Plan { kind: Kind::Ending, out_at: in_song(end as f64 - len / HOP), in_at, len, rise: len.min(0.3), hold: true }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 8000;

    fn tone(secs: f64, loud: impl Fn(f64) -> f64) -> Vec<f32> {
        (0..(secs * RATE as f64) as usize)
            .map(|i| {
                let t = i as f64 / RATE as f64;
                (loud(t) * (t * 440.0 * std::f64::consts::TAU).sin()) as f32
            })
            .collect()
    }
    /// A drum-like hit every `beat` seconds, the first at `first`.
    fn drums(secs: f64, first: f64, beat: f64) -> Vec<f32> {
        tone(secs, |t| if t < first { 0.0 } else { 0.05 + 0.6 * (-((t - first) % beat) * 18.0).exp() })
    }
    fn go(tail: &[f32], head: &[f32]) -> Plan {
        plan(tail, 200.0, head, 200.0, RATE, false)
    }
    fn close(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() <= by, "{a} should be about {b}");
    }

    #[test]
    fn an_album_that_runs_on_is_left_alone() {
        let on = tone(25.0, |_| 0.5);
        let p = plan(&on, 200.0, &on, 200.0, RATE, true);
        assert_eq!((p.kind, p.out_at, p.in_at, p.len), (Kind::Gapless, 200.0, 0.0, 0.0));
        // but a pause between two of its songs isn't music running on
        let ends = tone(25.0, |t| if t < 23.0 { 0.5 } else { 0.0 });
        assert_eq!(plan(&ends, 200.0, &on, 200.0, RATE, true).kind, Kind::Ending);
    }

    #[test]
    fn silence_around_an_ending_is_skipped() {
        // 3 s of silence at the end, 2 s at the start of the next
        let p = go(&tone(25.0, |t| if t < 22.0 { 0.5 } else { 0.0 }), &tone(25.0, |t| if t < 2.0 { 0.0 } else { 0.5 }));
        assert_eq!(p.kind, Kind::Ending);
        close(p.out_at + p.len, 197.0, 0.05);
        close(p.in_at, 2.0, 0.05);
        assert!(p.in_at <= 2.0, "the first note is whole");
        assert!(p.hold && p.len < 1.0);
    }

    #[test]
    fn the_next_song_comes_in_under_a_fade_out() {
        let p = go(&tone(25.0, |t| 0.5 * ((25.0 - t) / 10.0).min(1.0)), &tone(25.0, |_| 0.5));
        assert_eq!(p.kind, Kind::FadeOut);
        assert!(p.out_at > 192.0 && p.out_at < 198.0, "{p:?}");
        assert!(p.len >= 1.5 && p.len <= LONGEST);
    }

    #[test]
    fn a_soft_start_comes_in_earlier() {
        let p = go(&tone(25.0, |_| 0.5), &tone(25.0, |t| if t < 3.0 { 0.03 } else { 0.5 }));
        assert_eq!(p.kind, Kind::Ending);
        close(p.len, 2.8, 0.3);
    }

    #[test]
    fn matching_beats_land_on_each_other() {
        // whichever way the two are offset, a hit of one falls on a hit of the other
        for first in [0.1, 0.23, 0.41] {
            let p = go(&drums(25.0, 0.0, 0.5), &drums(25.0, first, 0.5));
            assert_eq!(p.kind, Kind::Beats, "{first}");
            close(p.len, 4.0, 0.1);
            // the tail starts 175 s in, with hits every half second
            let hit = (p.out_at + (first - p.in_at)) % 0.5;
            assert!(hit.min(0.5 - hit) <= 0.021, "off by {hit} at {first}");
            assert!(p.out_at + p.len <= 200.0);
        }
    }

    #[test]
    fn different_tempos_arent_forced_together() {
        assert_eq!(go(&drums(25.0, 0.0, 0.5), &drums(25.0, 0.0, 0.43)).kind, Kind::Ending);
    }

    #[test]
    fn odd_songs_still_get_a_sane_plan() {
        // silent, empty, and very short ones
        for (tail, a, head, b) in [
            (vec![0.0; 8000], 1.0, tone(1.0, |_| 0.5), 1.0),
            (vec![], 0.0, vec![], 0.0),
            (tone(1.0, |_| 0.5), 1.0, tone(0.5, |_| 0.5), 0.5),
            (drums(9.0, 0.0, 0.5), 9.0, drums(9.0, 0.0, 0.5), 9.0),
        ] {
            let p = plan(&tail, a, &head, b, RATE, false);
            assert!(p.out_at >= 0.0 && p.out_at <= a && p.in_at >= 0.0 && p.in_at <= b && p.len <= b, "{p:?}");
        }
    }

    #[test]
    fn loudness_stays_even_while_crossing() {
        let p = Plan { kind: Kind::Beats, out_at: 0.0, in_at: 0.0, len: 4.0, rise: 4.0, hold: false };
        assert_eq!(p.gains(0.0), (1.0, 0.0));
        for i in 0..=8 {
            let (o, n) = p.gains(i as f64 / 2.0);
            assert!((o * o + n * n - 1.0).abs() < 1e-5);
        }
        assert!(p.gains(4.0).0 < 1e-6 && p.gains(9.0).1 == 1.0);
    }
}
