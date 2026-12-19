//! Hiding messages in music, and finding them again in the spectrogram.
//!
//! A hidden message is a *frame* written into a narrow, high band of the spectrogram
//! (15–19 kHz by default): a fixed preamble, a small header, then the message, protected by
//! Reed-Solomon error correction and, if you give a passphrase, encrypted with
//! Argon2id + XChaCha20-Poly1305. The band is cleared of music first, and the frame is
//! repeated through the track so a cut or damaged section doesn't lose it.

pub mod crypto;
pub mod frame;
pub mod ink;
pub mod modem;
pub mod notch;

use serde::Serialize;

use crate::Error;
use crate::audio::Audio;
use frame::Header;
use modem::{Band, PAIRS, PREAMBLE_SYMBOLS};

pub use ink::{Ink, InkContent};

/// What gets hidden.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Payload {
    Text(String),
    File { name: String, data: Vec<u8> },
}

impl Payload {
    fn envelope(&self) -> Vec<u8> {
        let mut v = Vec::new();
        match self {
            Payload::Text(t) => {
                v.push(0);
                v.push(0);
                v.extend_from_slice(t.as_bytes());
            }
            Payload::File { name, data } => {
                let name = truncate_utf8(name, 255);
                v.push(1);
                v.push(name.len() as u8);
                v.extend_from_slice(name.as_bytes());
                v.extend_from_slice(data);
            }
        }
        v
    }

    fn from_envelope(v: &[u8]) -> Result<Payload, Error> {
        let (&kind, rest) = v.split_first().ok_or(Error::Damaged)?;
        let (&nlen, rest) = rest.split_first().ok_or(Error::Damaged)?;
        let nlen = nlen as usize;
        if rest.len() < nlen {
            return Err(Error::Damaged);
        }
        match kind {
            0 => Ok(Payload::Text(
                String::from_utf8_lossy(&rest[nlen..]).into_owned(),
            )),
            1 => Ok(Payload::File {
                name: String::from_utf8_lossy(&rest[..nlen]).into_owned(),
                data: rest[nlen..].to_vec(),
            }),
            _ => Err(Error::Damaged),
        }
    }

    pub fn len(&self) -> usize {
        self.envelope().len()
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Payload::Text(t) if t.is_empty())
    }
}

fn truncate_utf8(s: &str, max: usize) -> &str {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// How loud the data tones are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Strength {
    Subtle,
    #[default]
    Balanced,
    Strong,
}

impl Strength {
    /// Level of each tone, dBFS.
    pub fn tone_db(self) -> f32 {
        match self {
            Strength::Subtle => -56.0,
            Strength::Balanced => -47.0,
            Strength::Strong => -38.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct HideOptions {
    pub passphrase: Option<String>,
    pub strength: Strength,
    /// Lower edge of the data band in Hz (see [`modem::BAND_PRESETS_HZ`]).
    pub band_hz: f64,
    /// How many copies to write. `None` = as many as fit, up to 4.
    pub copies: Option<usize>,
    pub ink: Option<Ink>,
}

impl Default for HideOptions {
    fn default() -> Self {
        HideOptions {
            passphrase: None,
            strength: Strength::default(),
            band_hz: modem::BAND_PRESETS_HZ[0],
            copies: None,
            ink: None,
        }
    }
}

/// Where a frame lives in the audio.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Found {
    pub start: f64,
    pub end: f64,
    pub low_hz: f64,
    pub high_hz: f64,
    pub encrypted: bool,
    /// Size of the (possibly encrypted) message, in bytes.
    pub bytes: usize,
    /// 0..1, how cleanly the frame's preamble matched.
    pub confidence: f32,
    #[serde(skip)]
    origin: usize,
    #[serde(skip)]
    band: Band,
}

#[derive(Clone, Debug, Serialize)]
pub struct HideReport {
    pub copies: Vec<Found>,
    pub capacity: usize,
    pub message_bytes: usize,
}

#[derive(Clone, Debug)]
pub struct Revealed {
    pub payload: Payload,
    pub found: Found,
}

const LEAD_SECONDS: f64 = 0.5;
const GAP_SECONDS: f64 = 1.0;

fn header_symbols() -> usize {
    (frame::HEADER_BYTES * 8).div_ceil(PAIRS)
}

fn bits_to_symbols(bits: &[bool]) -> Vec<[bool; PAIRS]> {
    bits.chunks(PAIRS)
        .map(|c| {
            let mut s = [false; PAIRS];
            s[..c.len()].copy_from_slice(c);
            s
        })
        .collect()
}

fn frame_symbols(body_len: usize) -> usize {
    PREAMBLE_SYMBOLS + header_symbols() + (frame::coded_len(body_len) * 8).div_ceil(PAIRS)
}

fn band_for(audio: &Audio, band_hz: f64) -> Result<Band, Error> {
    let band = Band::from_low_hz(band_hz);
    if band.fits(audio.sample_rate) {
        Ok(band)
    } else {
        Err(Error::Invalid(format!(
            "a {:.0} Hz data band doesn't fit in {} Hz audio; choose a lower band",
            band_hz, audio.sample_rate
        )))
    }
}

/// How many bytes of message fit in this audio (without encryption; encryption costs
/// [`crypto::OVERHEAD`] more).
pub fn capacity(audio: &Audio, band_hz: f64) -> usize {
    if band_for(audio, band_hz).is_err() {
        return 0;
    }
    let usable = audio.duration() - 2.0 * LEAD_SECONDS;
    let symbols = (usable / modem::SYMBOL_SECONDS).floor() as isize
        - (PREAMBLE_SYMBOLS + header_symbols()) as isize;
    if symbols <= 0 {
        return 0;
    }
    let coded = symbols as usize * PAIRS / 8;
    // the body carries a 2-byte envelope header and, unencrypted, a 4-byte checksum
    frame::max_body_for(coded).saturating_sub(6)
}

/// Hide `payload` in `carrier`. Returns the new audio (same rate and channels).
pub fn hide(
    carrier: &Audio,
    payload: &Payload,
    opts: &HideOptions,
) -> Result<(Audio, HideReport), Error> {
    let band = band_for(carrier, opts.band_hz)?;
    let envelope = payload.envelope();
    let (body, flags) = match opts.passphrase.as_deref().filter(|p| !p.is_empty()) {
        Some(pass) => (crypto::seal(&envelope, pass), frame::FLAG_ENCRYPTED),
        None => {
            let mut b = envelope.clone();
            b.extend_from_slice(&frame::crc32(&envelope).to_be_bytes());
            (b, 0)
        }
    };
    let cap = capacity(carrier, opts.band_hz);
    let message_bytes = envelope.len().saturating_sub(2);
    let n_sym = frame_symbols(body.len());
    let sr = carrier.sample_rate;
    let frame_secs = n_sym as f64 * modem::SYMBOL_SECONDS;
    let usable = carrier.duration() - 2.0 * LEAD_SECONDS;
    if frame_secs > usable {
        let enc_overhead = if flags != 0 { crypto::OVERHEAD } else { 0 };
        return Err(Error::TooLarge {
            needed: message_bytes + enc_overhead,
            capacity: cap,
        });
    }

    let mut symbols = modem::preamble();
    symbols.extend(bits_to_symbols(&frame::bytes_to_bits(
        &Header {
            flags,
            body_len: body.len() as u32,
        }
        .encode(),
    )));
    symbols.extend(bits_to_symbols(&frame::bytes_to_bits(&frame::encode_body(
        &body,
    ))));

    let fit = ((usable + GAP_SECONDS) / (frame_secs + GAP_SECONDS))
        .floor()
        .max(1.0) as usize;
    let copies = opts.copies.unwrap_or(4).clamp(1, fit);
    // spread copies evenly over the track
    let slack = usable - copies as f64 * frame_secs;
    let gap = if copies > 1 {
        slack / (copies - 1) as f64
    } else {
        0.0
    };
    let origins: Vec<usize> = (0..copies)
        .map(|i| ((LEAD_SECONDS + i as f64 * (frame_secs + gap)) * sr as f64) as usize)
        .collect();

    // clear the band (whole track) and the ink area, then draw
    let mut rects = vec![notch::Rect {
        t0: f64::NEG_INFINITY,
        t1: f64::INFINITY,
        f0: band.low_hz() - modem::spacing_hz(),
        f1: band.high_hz() + modem::spacing_hz(),
    }];
    if let Some(ink) = &opts.ink {
        if ink.high_hz >= sr as f64 / 2.0 || ink.low_hz <= 0.0 || ink.high_hz <= ink.low_hz {
            return Err(Error::Invalid(
                "the ink band must sit between 0 Hz and half the sample rate".into(),
            ));
        }
        if ink.start + ink.duration() > carrier.duration() {
            return Err(Error::Invalid(
                "the ink is longer than the track; use shorter text or start it earlier".into(),
            ));
        }
        rects.push(ink.rect());
    }
    let frames = carrier.frames();
    let mut code = vec![0.0f32; frames];
    let amp = 10f32.powf(opts.strength.tone_db() / 20.0);
    for &o in &origins {
        modem::synthesize(&mut code, sr, band, o, &symbols, amp);
    }
    if let Some(ink) = &opts.ink {
        ink.draw(&mut code, sr);
    }

    let ch = carrier.channels;
    let mut out = carrier.samples.clone();
    let mut chan = vec![0.0f32; frames];
    for c in 0..ch {
        for (i, s) in chan.iter_mut().enumerate() {
            *s = out[i * ch + c];
        }
        notch::clear(&mut chan, sr, &rects);
        for (i, s) in chan.iter().enumerate() {
            out[i * ch + c] = s + code[i];
        }
    }
    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak > 0.999 {
        let g = 0.999 / peak;
        out.iter_mut().for_each(|s| *s *= g);
    }

    let copies = origins
        .iter()
        .map(|&origin| Found {
            start: origin as f64 / sr as f64,
            end: origin as f64 / sr as f64 + frame_secs,
            low_hz: band.low_hz(),
            high_hz: band.high_hz(),
            encrypted: flags != 0,
            bytes: body.len(),
            confidence: 1.0,
            origin,
            band,
        })
        .collect();
    Ok((
        Audio::new(sr, ch, out),
        HideReport {
            copies,
            capacity: cap,
            message_bytes,
        },
    ))
}

/// Find every hidden frame (no passphrase needed: headers aren't secret, messages are).
pub fn scan(audio: &Audio) -> Vec<Found> {
    let mono = audio.mono();
    scan_mono(&mono, audio.sample_rate)
}

pub fn scan_mono(mono: &[f32], sample_rate: u32) -> Vec<Found> {
    // the bands don't depend on each other, so each gets its own thread
    std::thread::scope(|scope| {
        let bands: Vec<_> = modem::BAND_PRESETS_HZ
            .iter()
            .map(|&hz| Band::from_low_hz(hz))
            .filter(|band| band.fits(sample_rate))
            .map(|band| scope.spawn(move || scan_band(mono, sample_rate, band)))
            .collect();
        bands
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    })
}

fn scan_band(mono: &[f32], sample_rate: u32, band: Band) -> Vec<Found> {
    let mut out = Vec::new();
    let mut demod = modem::Demod::new(sample_rate, band);
    for (origin, confidence) in modem::find_frames(mono, sample_rate, band) {
        let bits: Vec<bool> = (0..header_symbols())
            .flat_map(|i| {
                demod.bits(
                    mono,
                    modem::symbol_start(origin, PREAMBLE_SYMBOLS + i, sample_rate),
                )
            })
            .collect();
        let Some(h) = Header::decode(&frame::bits_to_bytes(&bits)) else {
            continue;
        };
        let secs = frame_symbols(h.body_len as usize) as f64 * modem::SYMBOL_SECONDS;
        let start = origin as f64 / sample_rate as f64;
        out.push(Found {
            start,
            end: start + secs,
            low_hz: band.low_hz(),
            high_hz: band.high_hz(),
            encrypted: h.encrypted(),
            bytes: h.body_len as usize,
            confidence: confidence.clamp(0.0, 1.0),
            origin,
            band,
        });
    }
    out
}

fn read_body(mono: &[f32], sample_rate: u32, f: &Found) -> Result<Vec<u8>, Error> {
    let mut demod = modem::Demod::new(sample_rate, f.band);
    let first = PREAMBLE_SYMBOLS + header_symbols();
    let n = (frame::coded_len(f.bytes) * 8).div_ceil(PAIRS);
    let bits: Vec<bool> = (first..first + n)
        .flat_map(|i| demod.bits(mono, modem::symbol_start(f.origin, i, sample_rate)))
        .collect();
    frame::decode_body(&frame::bits_to_bytes(&bits), f.bytes)
}

/// Find and read a hidden message. Tries each copy until one reads cleanly.
pub fn reveal(audio: &Audio, passphrase: Option<&str>) -> Result<Revealed, Error> {
    let mono = audio.mono();
    reveal_mono(&mono, audio.sample_rate, passphrase)
}

pub fn reveal_mono(
    mono: &[f32],
    sample_rate: u32,
    passphrase: Option<&str>,
) -> Result<Revealed, Error> {
    reveal_found(mono, sample_rate, &scan_mono(mono, sample_rate), passphrase)
}

/// Read a message from frames already located with [`scan_mono`] (avoids scanning twice).
pub fn reveal_found(
    mono: &[f32],
    sample_rate: u32,
    found: &[Found],
    passphrase: Option<&str>,
) -> Result<Revealed, Error> {
    if found.is_empty() {
        return Err(Error::NotFound);
    }
    let mut last = Error::Damaged;
    for f in found.iter().cloned() {
        let body = match read_body(mono, sample_rate, &f) {
            Ok(b) => b,
            Err(e) => {
                last = e;
                continue;
            }
        };
        let envelope = if f.encrypted {
            let Some(pass) = passphrase.filter(|p| !p.is_empty()) else {
                return Err(Error::NeedsPassphrase);
            };
            match crypto::open(&body, pass) {
                Ok(e) => e,
                Err(e) => {
                    // error correction succeeded, so the data is intact: the passphrase is wrong
                    return Err(e);
                }
            }
        } else {
            if body.len() < 4 {
                last = Error::Damaged;
                continue;
            }
            let (env, crc) = body.split_at(body.len() - 4);
            if frame::crc32(env).to_be_bytes() != crc {
                last = Error::Damaged;
                continue;
            }
            env.to_vec()
        };
        return Ok(Revealed {
            payload: Payload::from_envelope(&envelope)?,
            found: f,
        });
    }
    Err(last)
}

#[cfg(test)]
mod tests;
