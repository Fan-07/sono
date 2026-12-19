//! The one-shot commands: hide, reveal, scan, capacity, devices, update.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use sono_core::stego::{self, HideOptions, Ink, Payload, Strength};
use sono_core::{Error, audio};

use crate::style::{accent, bold, fmt_bytes, fmt_hz, fmt_time, grey};
use crate::{BandArg, HideArgs, RevealArgs, StrengthArg};

/// Status goes to stderr so stdout stays clean for the message itself.
macro_rules! say {
    ($($t:tt)*) => { eprintln!($($t)*) };
}

fn load(path: &Path) -> Result<audio::Audio> {
    let a = audio::decode(path)?;
    say!(
        "{} {}",
        grey("·"),
        grey(&format!(
            "{}  {}  {:.1} kHz",
            path.file_name().unwrap_or_default().to_string_lossy(),
            fmt_time(a.duration()),
            a.sample_rate as f64 / 1000.0
        ))
    );
    Ok(a)
}

fn passphrase(confirm: bool) -> Result<String> {
    if let Ok(p) = std::env::var("SONO_PASSPHRASE") {
        return Ok(p);
    }
    if !std::io::stdin().is_terminal() {
        bail!("this needs a passphrase; set SONO_PASSPHRASE when running without a terminal");
    }
    loop {
        let p = rpassword::prompt_password("  Passphrase: ")?;
        if p.is_empty() {
            say!("  {}", grey("can't be empty"));
            continue;
        }
        if !confirm {
            return Ok(p);
        }
        if rpassword::prompt_password("  Again:      ")? == p {
            return Ok(p);
        }
        say!("  {}", grey("those didn't match, try again"));
    }
}

fn unique(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let stem = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (1..)
        .map(|i| path.with_file_name(format!("{stem} ({i}){ext}")))
        .find(|p| !p.exists())
        .unwrap()
}

pub fn hide(a: HideArgs) -> Result<()> {
    let payload = match (&a.message, &a.file) {
        (Some(m), _) => Payload::Text(m.clone()),
        (None, Some(f)) => Payload::File {
            name: f
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            data: std::fs::read(f).with_context(|| format!("reading {}", f.display()))?,
        },
        (None, None) => {
            if std::io::stdin().is_terminal() {
                say!("  Type the message, then press Enter:");
            }
            let mut s = String::new();
            std::io::stdin().read_line(&mut s)?;
            Payload::Text(s.trim_end_matches(['\r', '\n']).to_string())
        }
    };
    let carrier = load(&a.carrier)?;
    let pass = if a.lock {
        Some(passphrase(true)?)
    } else {
        None
    };
    let ink = match (&a.ink, &a.ink_image) {
        (Some(t), _) => Some(Ink::text(t)),
        (None, Some(img)) => Some(Ink::image(stego::ink::load_image(img, 48)?)),
        _ => None,
    };
    let opts = HideOptions {
        passphrase: pass,
        strength: match a.strength {
            StrengthArg::Subtle => Strength::Subtle,
            StrengthArg::Balanced => Strength::Balanced,
            StrengthArg::Strong => Strength::Strong,
        },
        band_hz: a.band.hz(),
        copies: None,
        ink,
    };
    let (out_audio, report) = match stego::hide(&carrier, &payload, &opts) {
        Err(Error::Invalid(m)) if m.contains("doesn't fit") && a.band == BandArg::High => {
            bail!("{m}\n  try: --band mid  (or --band low)")
        }
        r => r?,
    };
    let out = a.out.unwrap_or_else(|| {
        let stem = a
            .carrier
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        unique(a.carrier.with_file_name(format!("{stem}.sono.wav")))
    });
    audio::write_wav(&out, &out_audio, if a.float { 32 } else { 16 })?;
    let f = &report.copies[0];
    let what = match &payload {
        Payload::Text(_) => "message".to_string(),
        Payload::File { name, .. } => format!("file {name}"),
    };
    say!(
        "\n  {} {} {}{}",
        accent("●"),
        bold(&format!("Hidden {what}")),
        grey(&format!(
            "· {} · {}–{} Hz · {} cop{}",
            fmt_bytes(report.message_bytes),
            fmt_hz(f.low_hz),
            fmt_hz(f.high_hz),
            report.copies.len(),
            if report.copies.len() == 1 { "y" } else { "ies" }
        )),
        if f.encrypted {
            grey(" · locked")
        } else {
            String::new()
        }
    );
    say!("    {}\n", out.display());
    if !f.encrypted {
        say!(
            "  {}",
            grey("Anyone with Sono can read it. Add --lock to encrypt it with a passphrase.")
        );
    }
    Ok(())
}

pub fn reveal(a: RevealArgs) -> Result<()> {
    let audio = load(&a.file)?;
    let mono = audio.mono();
    let found = stego::scan_mono(&mono, audio.sample_rate);
    let Some(first) = found.first() else {
        bail!("no hidden message in this file");
    };
    let pass = if first.encrypted {
        say!(
            "  {} {}",
            accent("●"),
            grey(&format!("locked message, {}", fmt_bytes(first.bytes)))
        );
        Some(passphrase(false)?)
    } else {
        None
    };
    let r = match stego::reveal_found(&mono, audio.sample_rate, &found, pass.as_deref()) {
        Err(Error::WrongPassphrase) => bail!("wrong passphrase"),
        r => r?,
    };
    match r.payload {
        Payload::Text(t) => {
            if std::io::stdout().is_terminal() {
                say!();
                println!("  {}\n", t.replace('\n', "\n  "));
            } else {
                println!("{t}");
            }
        }
        Payload::File { name, data } => {
            let safe = Path::new(&name)
                .file_name()
                .map(PathBuf::from)
                .unwrap_or_else(|| "hidden-file".into());
            let out = a.out.unwrap_or_else(|| unique(safe));
            std::fs::write(&out, &data).with_context(|| format!("writing {}", out.display()))?;
            say!(
                "\n  {} {} {}\n",
                accent("●"),
                bold("Saved hidden file"),
                grey(&format!("{} · {}", out.display(), fmt_bytes(data.len())))
            );
        }
    }
    Ok(())
}

pub fn scan(path: &Path) -> Result<()> {
    let audio = load(path)?;
    let found = stego::scan(&audio);
    if found.is_empty() {
        say!("\n  {}\n", grey("No hidden messages."));
        return Ok(());
    }
    say!();
    for f in &found {
        println!(
            "  {} {}–{}  {}–{} Hz  {}  {}",
            accent("●"),
            fmt_time(f.start),
            fmt_time(f.end),
            fmt_hz(f.low_hz),
            fmt_hz(f.high_hz),
            fmt_bytes(f.bytes),
            if f.encrypted { "locked" } else { "open" }
        );
    }
    say!(
        "\n  {}",
        grey("Each line is one copy of the same message. Read it with `sono reveal`.")
    );
    Ok(())
}

pub fn capacity(path: &Path, band: BandArg) -> Result<()> {
    let audio = load(path)?;
    let cap = stego::capacity(&audio, band.hz());
    if cap == 0 {
        bail!("this track is too short, or its sample rate too low for this band (try --band mid)");
    }
    println!(
        "\n  {} {}",
        bold(&fmt_bytes(cap)),
        grey(&format!(
            "of text or a file ({} with --lock)",
            fmt_bytes(cap.saturating_sub(stego::crypto::OVERHEAD))
        ))
    );
    say!();
    Ok(())
}

pub fn devices() -> Result<()> {
    let ds = sono_core::engine::output_devices();
    if ds.is_empty() {
        bail!("no audio output devices found");
    }
    for d in ds {
        println!("  {d}");
    }
    say!(
        "\n  {}",
        grey("Use part of a name with `sono play --device`.")
    );
    Ok(())
}

/// `sono update`: find the newest release and install it the same way Sono was installed.
pub fn update(check: bool, force: bool) -> Result<()> {
    use sono_core::update as up;
    let latest = up::latest_version().map_err(anyhow::Error::msg)?;
    let newer = up::is_newer(&latest, up::CURRENT);
    if !newer && !force {
        say!("{} you have the newest Sono ({})", accent("✓"), up::CURRENT);
        return Ok(());
    }
    if newer {
        say!(
            "Sono {} is out (you have {}). What's new: {}",
            bold(&latest),
            up::CURRENT,
            up::release_page(&latest)
        );
    }
    if check {
        say!(
            "  {}",
            grey(&format!("run `{}` to install it", up::UPDATE_COMMAND))
        );
        return Ok(());
    }

    if cfg!(windows) {
        say!("downloading the installer…");
        up::start_windows_installer(&latest).map_err(anyhow::Error::msg)?;
        say!("the installer is open: click through it and Sono {latest} replaces this version.");
        return Ok(());
    }
    if !cfg!(any(target_os = "linux", target_os = "macos")) {
        bail!(
            "updating from here only works on Linux, macOS and Windows; get Sono {latest} from {}",
            up::release_page(&latest)
        );
    }

    // Linux and macOS: run the one-line installer again. On Linux it picks pacman/apt/dnf/zypper
    // or the AppImage, whichever installed Sono in the first place, and asks for your password if
    // it needs it. On a Mac it swaps Sono.app for the new one, wherever it is.
    let script = up::install_line(&latest).map_err(anyhow::Error::msg)?;
    let ok = std::process::Command::new("sh")
        .args(["-c", &script])
        .status()
        .context("couldn't start the installer")?
        .success();
    if !ok {
        bail!("the update didn't finish (see above)");
    }
    Ok(())
}
