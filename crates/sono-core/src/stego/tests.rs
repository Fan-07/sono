use super::*;
use crate::audio::{self, Audio};

/// Ten seconds of something music-like: chords, a beat, hiss, and plenty of energy up in
/// the data band, so the modem has to cope with a real-ish host.
fn music(sr: u32, secs: f64, channels: usize) -> Audio {
    let n = (sr as f64 * secs) as usize;
    let mut seed = 7u32;
    let mut noise = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    };
    let mut x = Vec::with_capacity(n * channels);
    for i in 0..n {
        let t = i as f64 / sr as f64;
        let chord: f64 = [220.0, 277.2, 329.6, 440.0]
            .iter()
            .map(|f| (std::f64::consts::TAU * f * t).sin())
            .sum::<f64>()
            * 0.08;
        let beat = (-((t % 0.5) * 18.0)).exp() * (std::f64::consts::TAU * 60.0 * t).sin() * 0.4;
        let air = (std::f64::consts::TAU * 16500.0 * t).sin() * 0.05
            + (std::f64::consts::TAU * 17700.0 * t).sin() * 0.03;
        let base = (chord + beat + air) as f32;
        for c in 0..channels {
            x.push(base + noise() * 0.02 * (c as f32 + 1.0));
        }
    }
    Audio::new(sr, channels, x)
}

fn hide_text(a: &Audio, text: &str, pass: Option<&str>) -> (Audio, HideReport) {
    let opts = HideOptions {
        passphrase: pass.map(String::from),
        ..Default::default()
    };
    hide(a, &Payload::Text(text.into()), &opts).unwrap()
}

#[test]
fn text_roundtrip_through_16_bit_wav() {
    let carrier = music(44100, 10.0, 2);
    let (stego, report) = hide_text(&carrier, "the owl flies at midnight", None);
    assert!(report.copies.len() >= 2);
    let dir = std::env::temp_dir().join(format!("sono-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("hidden.wav");
    audio::write_wav(&path, &stego, 16).unwrap();
    let back = audio::decode(&path).unwrap();
    let r = reveal(&back, None).unwrap();
    assert_eq!(r.payload, Payload::Text("the owl flies at midnight".into()));
    assert!(!r.found.encrypted);
    let found = scan(&back);
    assert_eq!(found.len(), report.copies.len());
    for (f, c) in found.iter().zip(&report.copies) {
        assert!((f.start - c.start).abs() < 0.01, "{f:?} vs {c:?}");
    }
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn passphrases() {
    let (stego, _) = hide_text(&music(44100, 8.0, 2), "secret", Some("hunter2"));
    assert!(scan(&stego)[0].encrypted);
    assert!(matches!(reveal(&stego, None), Err(Error::NeedsPassphrase)));
    assert!(matches!(
        reveal(&stego, Some("hunter3")),
        Err(Error::WrongPassphrase)
    ));
    assert_eq!(
        reveal(&stego, Some("hunter2")).unwrap().payload,
        Payload::Text("secret".into())
    );
}

#[test]
fn files_roundtrip() {
    let data: Vec<u8> = (0..400u32).map(|i| (i * 31 % 256) as u8).collect();
    let p = Payload::File {
        name: "key.bin".into(),
        data,
    };
    let (stego, _) = hide(&music(48000, 10.0, 1), &p, &HideOptions::default()).unwrap();
    assert_eq!(reveal(&stego, None).unwrap().payload, p);
}

#[test]
fn survives_gain_noise_trimming_and_resampling() {
    let (stego, report) = hide_text(&music(44100, 12.0, 2), "still here", Some("pw"));
    assert!(report.copies.len() >= 2);
    // quieter, with added hiss, and the first 40% of the track cut off (kills copy 1)
    let cut = (stego.frames() as f64 * 0.4) as usize * 2;
    let mut seed = 99u32;
    let damaged: Vec<f32> = stego.samples[cut..]
        .iter()
        .map(|s| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            s * 0.5 + ((seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.002
        })
        .collect();
    let damaged = Audio::new(44100, 2, damaged);
    assert_eq!(
        reveal(&damaged, Some("pw")).unwrap().payload,
        Payload::Text("still here".into())
    );
    let resampled = audio::resample(&damaged, 48000).unwrap();
    assert_eq!(
        reveal(&resampled, Some("pw")).unwrap().payload,
        Payload::Text("still here".into())
    );
}

#[test]
fn survives_mp3_when_ffmpeg_is_available() {
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_err()
    {
        eprintln!("ffmpeg not installed; skipping");
        return;
    }
    let (stego, _) = hide_text(&music(44100, 10.0, 2), "compressed", None);
    let dir = std::env::temp_dir().join(format!("sono-mp3-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("a.wav");
    let mp3 = dir.join("a.mp3");
    audio::write_wav(&wav, &stego, 16).unwrap();
    let ok = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(&wav)
        .args(["-b:a", "320k"])
        .arg(&mp3)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let back = audio::decode(&mp3).unwrap();
    assert_eq!(
        reveal(&back, None).unwrap().payload,
        Payload::Text("compressed".into())
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn plain_music_has_nothing() {
    assert!(scan(&music(44100, 6.0, 2)).is_empty());
    assert!(matches!(
        reveal(&music(44100, 6.0, 2), None),
        Err(Error::NotFound)
    ));
}

#[test]
fn too_large_and_capacity() {
    let a = music(44100, 4.0, 1);
    let cap = capacity(&a, 15000.0);
    assert!(cap > 100 && cap < 1000, "cap {cap}");
    let fits = "x".repeat(cap);
    assert!(hide(&a, &Payload::Text(fits), &HideOptions::default()).is_ok());
    let big = "x".repeat(cap + 1);
    match hide(&a, &Payload::Text(big), &HideOptions::default()) {
        Err(Error::TooLarge { capacity, .. }) => assert_eq!(capacity, cap),
        other => panic!("{other:?}"),
    }
    assert!(capacity(&music(44100, 10.0, 1), 15000.0) > cap * 2);
}

#[test]
fn low_sample_rate_needs_a_lower_band() {
    let a = music(22050, 6.0, 1);
    assert!(matches!(
        hide(&a, &Payload::Text("hi".into()), &HideOptions::default()),
        Err(Error::Invalid(_))
    ));
    let opts = HideOptions {
        band_hz: 5000.0,
        ..Default::default()
    };
    let (s, _) = hide(&a, &Payload::Text("hi".into()), &opts).unwrap();
    assert_eq!(
        reveal(&s, None).unwrap().payload,
        Payload::Text("hi".into())
    );
}

#[test]
fn ink_and_data_coexist() {
    let opts = HideOptions {
        ink: Some(Ink::text("SONO")),
        ..Default::default()
    };
    let (s, _) = hide(&music(44100, 8.0, 2), &Payload::Text("both".into()), &opts).unwrap();
    assert_eq!(
        reveal(&s, None).unwrap().payload,
        Payload::Text("both".into())
    );
    let too_long = HideOptions {
        ink: Some(Ink::text(&"LONG TEXT ".repeat(20))),
        ..Default::default()
    };
    assert!(matches!(
        hide(&music(44100, 8.0, 2), &Payload::Text("x".into()), &too_long),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn unicode_and_empty_messages() {
    let (s, _) = hide_text(&music(44100, 6.0, 1), "héllo ✦ 世界", None);
    assert_eq!(
        reveal(&s, None).unwrap().payload,
        Payload::Text("héllo ✦ 世界".into())
    );
    let (s, _) = hide_text(&music(44100, 6.0, 1), "", None);
    assert_eq!(
        reveal(&s, None).unwrap().payload,
        Payload::Text(String::new())
    );
}
