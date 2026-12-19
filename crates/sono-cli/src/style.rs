//! Terminal colours. Monochrome with one red accent; falls back to 256 colours when the
//! terminal doesn't do true colour, and to no colour with NO_COLOR or when piped.

use std::io::IsTerminal;

use ratatui::style::Color;

pub const RED: [u8; 3] = [255, 59, 48];

fn truecolor() -> bool {
    std::env::var("COLORTERM")
        .map(|v| v.contains("truecolor") || v.contains("24bit"))
        .unwrap_or(false)
        || cfg!(windows)
}

/// An RGB colour, approximated for 256-colour terminals.
pub fn rgb(c: [u8; 3]) -> Color {
    if truecolor() {
        return Color::Rgb(c[0], c[1], c[2]);
    }
    let [r, g, b] = c;
    if r.abs_diff(g) < 12 && g.abs_diff(b) < 12 {
        let v = r as u16;
        return if v < 8 {
            Color::Indexed(16)
        } else if v > 247 {
            Color::Indexed(231)
        } else {
            Color::Indexed(232 + ((v - 8) * 24 / 240) as u8)
        };
    }
    let q = |v: u8| (v as u16 * 5 / 255) as u8;
    Color::Indexed(16 + 36 * q(r) + 6 * q(g) + q(b))
}

pub fn red() -> Color {
    rgb(RED)
}
pub fn dim() -> Color {
    rgb([110, 110, 114])
}
pub fn faint() -> Color {
    rgb([52, 52, 56])
}

fn plain() -> bool {
    std::env::var_os("NO_COLOR").is_some() || !std::io::stdout().is_terminal()
}

pub fn paint_err(s: &str) -> String {
    if plain() {
        s.into()
    } else {
        format!("\x1b[38;2;255;59;48m{s}\x1b[0m")
    }
}
pub fn bold(s: &str) -> String {
    if plain() {
        s.into()
    } else {
        format!("\x1b[1m{s}\x1b[0m")
    }
}
pub fn grey(s: &str) -> String {
    if plain() {
        s.into()
    } else {
        format!("\x1b[38;5;245m{s}\x1b[0m")
    }
}
pub fn accent(s: &str) -> String {
    if plain() {
        s.into()
    } else {
        format!("\x1b[38;2;255;59;48m{s}\x1b[0m")
    }
}

pub fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub fn fmt_hz(hz: f64) -> String {
    if hz >= 1000.0 {
        let k = hz / 1000.0;
        if (k - k.round()).abs() < 0.05 {
            format!("{}k", k.round())
        } else {
            format!("{k:.1}k")
        }
    } else {
        format!("{}", hz.round())
    }
}

pub fn fmt_bytes(n: usize) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1 << 20 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.1} MB", n as f64 / 1048576.0)
    }
}
