//! `sono graph`: the spectrogram, with every axis labelled, in the terminal or as a PNG.
//! Hidden messages are outlined in red; press `r` to read one.

use std::time::Duration;

use anyhow::{Context, Result};
use image::{Rgb, RgbImage};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Widget, Wrap};
use sono_core::dsp::{Spectrogram, spectrogram};
use sono_core::stego::{self, Found, Payload};
use sono_core::{Error, audio, colormap, font};

use crate::GraphArgs;
use crate::style::{dim, faint, fmt_bytes, fmt_hz, fmt_time, red, rgb};

const FLOOR_DB: f32 = -100.0;
const LOG_MIN_HZ: f64 = 30.0;

/// Frequency at vertical position `y` (0 = top) of `h` rows.
fn freq_at(y: f64, h: f64, max_hz: f64, log: bool) -> f64 {
    let t = 1.0 - y / h;
    if log {
        LOG_MIN_HZ * (max_hz / LOG_MIN_HZ).powf(t)
    } else {
        max_hz * t
    }
}

/// Row (0 = top, fractional) where `hz` sits.
fn row_of(hz: f64, h: f64, max_hz: f64, log: bool) -> f64 {
    let t = if log {
        (hz.max(LOG_MIN_HZ) / LOG_MIN_HZ).ln() / (max_hz / LOG_MIN_HZ).ln()
    } else {
        hz / max_hz
    };
    (1.0 - t) * h
}

/// Sample a spectrogram onto a `w`×`h` grid of levels (0..1). Each cell takes the loudest
/// bin it covers, so thin lines (like the data strip) never disappear.
fn grid(sg: &Spectrogram, w: usize, h: usize, log: bool) -> Vec<f32> {
    let max_hz = sg.max_hz();
    let bin_hz = max_hz / (sg.bins - 1) as f64;
    let ranges: Vec<(usize, usize)> = (0..h)
        .map(|y| {
            let f_hi = freq_at(y as f64, h as f64, max_hz, log);
            let f_lo = freq_at(y as f64 + 1.0, h as f64, max_hz, log);
            let a = ((f_lo / bin_hz).round() as usize).min(sg.bins - 1);
            let b = ((f_hi / bin_hz).round() as usize).clamp(a, sg.bins - 1);
            (a, b)
        })
        .collect();
    let mut out = vec![0.0; w * h];
    for x in 0..w {
        let col = (x * sg.cols / w.max(1)).min(sg.cols - 1);
        for (y, &(a, b)) in ranges.iter().enumerate() {
            let db = (a..=b).map(|bin| sg.at(col, bin)).fold(f32::MIN, f32::max);
            out[y * w + x] = colormap::level(db, FLOOR_DB);
        }
    }
    out
}

fn nice_time_step(span: f64, max_ticks: usize) -> f64 {
    let raw = span / max_ticks.max(1) as f64;
    [
        0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0,
    ]
    .into_iter()
    .find(|&s| s >= raw)
    .unwrap_or(1200.0)
}

fn freq_ticks(max_hz: f64, log: bool) -> Vec<f64> {
    if log {
        [
            50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0, 20000.0,
        ]
        .into_iter()
        .filter(|&f| f < max_hz * 0.97)
        .collect()
    } else {
        let step = if max_hz > 15000.0 {
            4000.0
        } else if max_hz > 6000.0 {
            2000.0
        } else {
            1000.0
        };
        (1..)
            .map(|i| i as f64 * step)
            .take_while(|&f| f < max_hz * 0.97)
            .collect()
    }
}

fn status_line(found: &[Found]) -> String {
    match found.first() {
        None => "nothing hidden".into(),
        Some(f) => format!(
            "hidden message · {} · {}{}",
            fmt_bytes(f.bytes),
            if f.encrypted { "locked" } else { "open" },
            if found.len() > 1 {
                format!(" · {} copies", found.len())
            } else {
                String::new()
            }
        ),
    }
}

pub fn run(a: GraphArgs) -> Result<()> {
    let audio = audio::decode(&a.file)?;
    let mono = audio.mono();
    let found = stego::scan_mono(&mono, audio.sample_rate);
    let name = a
        .file
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    match &a.out {
        Some(out) => {
            let (w, h) = a
                .size
                .split_once('x')
                .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
                .filter(|&(w, h)| (400..=8000).contains(&w) && (300..=8000).contains(&h))
                .context("--size must look like 1600x900 (400–8000 wide, 300–8000 tall)")?;
            let img = render_png(
                &mono,
                audio.sample_rate,
                &found,
                &name,
                Png {
                    w,
                    h,
                    log: a.log,
                    light: a.light,
                },
            );
            img.save(out)
                .with_context(|| format!("saving {}", out.display()))?;
            eprintln!("  saved {}", out.display());
            Ok(())
        }
        None => viewer(&mono, audio.sample_rate, found, &name, a.log),
    }
}

// ---------------------------------------------------------------- terminal viewer

struct Viewer<'a> {
    mono: &'a [f32],
    sr: u32,
    found: Vec<Found>,
    name: String,
    t0: f64,
    t1: f64,
    log: bool,
    duration: f64,
    asking: Option<String>,
    message: Option<String>,
    cache: Option<(ViewKey, Vec<f32>)>,
}

/// What a cached grid was drawn for: start, end, width, height, log scale.
type ViewKey = (f64, f64, u16, u16, bool);

fn viewer(mono: &[f32], sr: u32, found: Vec<Found>, name: &str, log: bool) -> Result<()> {
    let duration = mono.len() as f64 / sr as f64;
    let mut v = Viewer {
        mono,
        sr,
        found,
        name: name.into(),
        t0: 0.0,
        t1: duration,
        log,
        duration,
        asking: None,
        message: None,
        cache: None,
    };
    let mut term = ratatui::init();
    let r = (|| -> Result<()> {
        loop {
            term.draw(|f| {
                let a = f.area();
                v.draw(f.buffer_mut(), a)
            })?;
            if !event::poll(Duration::from_millis(250))? {
                continue;
            }
            let Event::Key(k) = event::read()? else {
                continue;
            };
            if k.kind == KeyEventKind::Release {
                continue;
            }
            if let Some(input) = v.asking.as_mut() {
                match k.code {
                    KeyCode::Enter => {
                        let p = std::mem::take(input);
                        v.asking = None;
                        v.open(Some(&p));
                    }
                    KeyCode::Esc => v.asking = None,
                    KeyCode::Backspace => {
                        input.pop();
                    }
                    KeyCode::Char(c) => input.push(c),
                    _ => {}
                }
                continue;
            }
            if v.message.is_some() {
                v.message = None;
                continue;
            }
            let span = v.t1 - v.t0;
            match k.code {
                KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return Ok(()),
                KeyCode::Left => v.pan(-span * 0.15),
                KeyCode::Right => v.pan(span * 0.15),
                KeyCode::Up | KeyCode::Char('+') | KeyCode::Char('=') => v.zoom(0.6),
                KeyCode::Down | KeyCode::Char('-') => v.zoom(1.0 / 0.6),
                KeyCode::Char('0') | KeyCode::Home => {
                    v.t0 = 0.0;
                    v.t1 = v.duration;
                }
                KeyCode::Char('l') => v.log = !v.log,
                KeyCode::Char('r') | KeyCode::Enter => match v.found.first() {
                    None => v.message = Some("Nothing is hidden in this file.".into()),
                    Some(f) if f.encrypted => v.asking = Some(String::new()),
                    Some(_) => v.open(None),
                },
                _ => {}
            }
        }
    })();
    ratatui::restore();
    r
}

impl Viewer<'_> {
    fn pan(&mut self, d: f64) {
        let span = self.t1 - self.t0;
        self.t0 = (self.t0 + d).clamp(0.0, (self.duration - span).max(0.0));
        self.t1 = self.t0 + span;
    }

    fn zoom(&mut self, k: f64) {
        let c = (self.t0 + self.t1) / 2.0;
        let span = ((self.t1 - self.t0) * k).clamp(0.5, self.duration);
        self.t0 = (c - span / 2.0).clamp(0.0, (self.duration - span).max(0.0));
        self.t1 = self.t0 + span;
    }

    fn open(&mut self, pass: Option<&str>) {
        self.message = Some(match stego::reveal_mono(self.mono, self.sr, pass) {
            Ok(r) => match r.payload {
                Payload::Text(t) => t,
                Payload::File { name, data } => format!(
                    "A hidden file: {name} ({}).\nSave it with: sono reveal <this file>",
                    fmt_bytes(data.len())
                ),
            },
            Err(Error::WrongPassphrase) => "Wrong passphrase.".into(),
            Err(e) => format!("{e}."),
        });
    }

    fn draw(&mut self, buf: &mut Buffer, area: Rect) {
        if area.width < 40 || area.height < 12 {
            buf.set_string(0, 0, "make the window larger", Style::default().fg(dim()));
            return;
        }
        let left = 7u16;
        let right = 9u16;
        let plot = Rect {
            x: area.x + left,
            y: area.y + 2,
            width: area.width - left - right,
            height: area.height - 5,
        };
        let max_hz = self.sr as f64 / 2.0;

        // header
        buf.set_string(area.x + 1, area.y, "●", Style::default().fg(red()));
        buf.set_string(
            area.x + 3,
            area.y,
            &self.name,
            Style::default().add_modifier(Modifier::BOLD),
        );
        let st = status_line(&self.found);
        buf.set_string(
            area.x + area.width - st.chars().count() as u16 - 1,
            area.y,
            &st,
            Style::default().fg(if self.found.is_empty() { dim() } else { red() }),
        );

        // the spectrogram, two rows per cell
        let key = (self.t0, self.t1, plot.width, plot.height, self.log);
        if self.cache.as_ref().map(|c| c.0) != Some(key) {
            let sg = spectrogram(
                self.mono,
                self.sr,
                self.t0,
                self.t1,
                2048,
                plot.width as usize,
            );
            self.cache = Some((
                key,
                grid(&sg, plot.width as usize, plot.height as usize * 2, self.log),
            ));
        }
        let g = &self.cache.as_ref().unwrap().1;
        let w = plot.width as usize;
        for y in 0..plot.height as usize {
            for x in 0..w {
                let top = g[(2 * y) * w + x];
                let bot = g[(2 * y + 1) * w + x];
                if let Some(c) = buf.cell_mut((plot.x + x as u16, plot.y + y as u16)) {
                    c.set_char('▀')
                        .set_fg(rgb(colormap::dark(top)))
                        .set_bg(rgb(colormap::dark(bot)));
                }
            }
        }

        // hidden frames: a red dotted outline
        let span = self.t1 - self.t0;
        for f in &self.found {
            let xa = ((f.start - self.t0) / span * w as f64).round();
            let xb = ((f.end - self.t0) / span * w as f64).round();
            if xb < 0.0 || xa >= w as f64 {
                continue;
            }
            let ya = (row_of(f.high_hz + 80.0, plot.height as f64 * 2.0, max_hz, self.log) / 2.0)
                .floor() as i32
                - 1;
            let yb = (row_of(f.low_hz - 80.0, plot.height as f64 * 2.0, max_hz, self.log) / 2.0)
                .ceil() as i32;
            for x in (xa.max(0.0) as usize)..(xb.min(w as f64) as usize) {
                for yy in [ya, yb] {
                    if yy >= 0
                        && (yy as u16) < plot.height
                        && x % 2 == 0
                        && let Some(c) = buf.cell_mut((plot.x + x as u16, plot.y + yy as u16))
                    {
                        c.set_char('┄')
                            .set_fg(red())
                            .set_bg(ratatui::style::Color::Reset);
                    }
                }
            }
        }

        // frequency axis
        let ph = plot.height as f64;
        for f in freq_ticks(max_hz, self.log) {
            let y = (row_of(f, ph * 2.0, max_hz, self.log) / 2.0) as u16;
            if y < plot.height {
                let l = fmt_hz(f);
                buf.set_string(
                    plot.x - 1 - l.len() as u16,
                    plot.y + y,
                    &l,
                    Style::default().fg(dim()),
                );
            }
        }
        buf.set_string(
            area.x + 1,
            plot.y + plot.height - 1,
            "Hz",
            Style::default().fg(faint()),
        );

        // time axis
        let step = nice_time_step(span, (plot.width / 10) as usize);
        let mut t = (self.t0 / step).ceil() * step;
        let ty = plot.y + plot.height;
        while t <= self.t1 {
            let x = plot.x + ((t - self.t0) / span * w as f64) as u16;
            let l = fmt_time(t)
                + if step < 1.0 {
                    format!(".{}", ((t.fract() * 10.0).round() as u32) % 10)
                } else {
                    String::new()
                }
                .as_str();
            if x + (l.len() as u16) < plot.x + plot.width + 3 {
                buf.set_string(x, ty, "╵", Style::default().fg(faint()));
                buf.set_string(x, ty + 1, &l, Style::default().fg(dim()));
            }
            t += step;
        }

        // level bar (right)
        let bx = plot.x + plot.width + 2;
        for y in 0..plot.height {
            let lv = 1.0 - y as f32 / (plot.height - 1) as f32;
            buf.set_string(
                bx,
                plot.y + y,
                "██",
                Style::default().fg(rgb(colormap::dark(lv))),
            );
        }
        buf.set_string(bx + 3, plot.y, "0", Style::default().fg(dim()));
        buf.set_string(
            bx + 3,
            plot.y + plot.height - 1,
            "-100",
            Style::default().fg(dim()),
        );
        buf.set_string(
            bx + 3,
            plot.y + plot.height / 2,
            "dB",
            Style::default().fg(faint()),
        );

        // footer
        let keys = if self.found.is_empty() {
            "← → move   ↑ ↓ zoom   l log scale   q quit"
        } else {
            "r read   ← → move   ↑ ↓ zoom   l log scale   q quit"
        };
        buf.set_string(
            area.x + 1,
            area.y + area.height - 1,
            keys,
            Style::default().fg(faint()),
        );

        if let Some(input) = &self.asking {
            let r = centered(area, 44, 5);
            Clear.render(r, buf);
            Paragraph::new(format!(
                "\n  Passphrase  {}",
                "•".repeat(input.chars().count())
            ))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(red())),
            )
            .render(r, buf);
        } else if let Some(m) = &self.message {
            let lines = m.lines().count() as u16 + m.len() as u16 / 50;
            let r = centered(area, 60, (lines + 4).min(area.height - 2));
            Clear.render(r, buf);
            Paragraph::new(format!("\n{m}"))
                .wrap(Wrap { trim: false })
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_type(BorderType::Rounded)
                        .border_style(Style::default().fg(faint()))
                        .padding(ratatui::widgets::Padding::horizontal(2)),
                )
                .render(r, buf);
        }
    }
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

// ---------------------------------------------------------------- PNG

fn dot_text(img: &mut RgbImage, text: &str, x: i32, y: i32, scale: i32, color: [u8; 3]) -> i32 {
    let rows = font::render(text);
    let w = rows.first().map_or(0, Vec::len) as i32;
    let r2 = (scale as f32 * 0.42).powi(2);
    for (gy, row) in rows.iter().enumerate() {
        for (gx, &on) in row.iter().enumerate() {
            if !on {
                continue;
            }
            let cx = x + gx as i32 * scale + scale / 2;
            let cy = y + gy as i32 * scale + scale / 2;
            for dy in -scale..=scale {
                for dx in -scale..=scale {
                    if (dx * dx + dy * dy) as f32 <= r2 {
                        let (px, py) = (cx + dx, cy + dy);
                        if px >= 0
                            && py >= 0
                            && (px as u32) < img.width()
                            && (py as u32) < img.height()
                        {
                            img.put_pixel(px as u32, py as u32, Rgb(color));
                        }
                    }
                }
            }
        }
    }
    w * scale
}

fn text_width(text: &str, scale: i32) -> i32 {
    font::render(text).first().map_or(0, Vec::len) as i32 * scale
}

/// Size and look of an exported picture.
pub struct Png {
    pub w: u32,
    pub h: u32,
    pub log: bool,
    pub light: bool,
}

pub fn render_png(mono: &[f32], sr: u32, found: &[Found], name: &str, png: Png) -> RgbImage {
    let Png { w, h, log, light } = png;
    let (bg, fg, muted, line) = if light {
        (
            [250, 250, 250],
            [20, 20, 22],
            [130, 130, 136],
            [210, 210, 214],
        )
    } else {
        ([8, 8, 9], [236, 236, 236], [120, 120, 126], [44, 44, 48])
    };
    let cmap = if light {
        colormap::light
    } else {
        colormap::dark
    };
    let accent = if light { [215, 25, 33] } else { [255, 59, 48] };
    let mut img = RgbImage::from_pixel(w, h, Rgb(bg));
    let s = (w as i32 / 800).max(2); // dot size for labels
    let (ml, mr, mt, mb) = (16 * s + 40, 18 * s + 40, 16 * s + 40, 14 * s + 30);
    let pw = w as i32 - ml - mr;
    let ph = h as i32 - mt - mb;
    let duration = mono.len() as f64 / sr as f64;
    let max_hz = sr as f64 / 2.0;

    let sg = spectrogram(mono, sr, 0.0, duration, 2048, pw as usize);
    let g = grid(&sg, pw as usize, ph as usize, log);
    for y in 0..ph {
        for x in 0..pw {
            img.put_pixel(
                (ml + x) as u32,
                (mt + y) as u32,
                Rgb(cmap(g[(y * pw + x) as usize])),
            );
        }
    }

    // title + status
    dot_text(&mut img, &name.to_uppercase(), ml, mt - 12 * s, s + 1, fg);
    let st = status_line(found).to_uppercase();
    let sw = text_width(&st, s);
    dot_text(
        &mut img,
        &st,
        ml + pw - sw,
        mt - 10 * s,
        s,
        if found.is_empty() { muted } else { accent },
    );

    // axes
    for x in ml..ml + pw {
        img.put_pixel(x as u32, (mt + ph) as u32, Rgb(line));
    }
    for y in mt..mt + ph {
        img.put_pixel((ml - 1) as u32, y as u32, Rgb(line));
    }
    for f in freq_ticks(max_hz, log) {
        let y = mt + row_of(f, ph as f64, max_hz, log) as i32;
        let l = fmt_hz(f).to_uppercase();
        dot_text(
            &mut img,
            &l,
            ml - 8 - text_width(&l, s),
            y - 7 * s / 2,
            s,
            muted,
        );
        for x in ml - 5..ml - 1 {
            img.put_pixel(x as u32, y as u32, Rgb(line));
        }
    }
    dot_text(&mut img, "HZ", ml - 8 - text_width("HZ", s), mt, s, muted);
    let step = nice_time_step(duration, (pw / (40 * s)) as usize);
    let mut t = 0.0;
    while t <= duration + 1e-6 {
        let x = ml + (t / duration * pw as f64) as i32;
        for y in mt + ph..mt + ph + 5 {
            img.put_pixel(x.min(ml + pw - 1) as u32, y as u32, Rgb(line));
        }
        let l = fmt_time(t);
        let lw = text_width(&l, s);
        dot_text(
            &mut img,
            &l,
            (x - lw / 2).clamp(ml, ml + pw - lw),
            mt + ph + 10,
            s,
            muted,
        );
        t += step;
    }

    // level bar
    let bx = ml + pw + 14;
    for y in 0..ph {
        let c = cmap(1.0 - y as f32 / ph as f32);
        for x in bx..bx + 3 * s {
            img.put_pixel(x as u32, (mt + y) as u32, Rgb(c));
        }
    }
    dot_text(&mut img, "0", bx + 3 * s + 6, mt, s, muted);
    dot_text(&mut img, "-100", bx + 3 * s + 6, mt + ph - 7 * s, s, muted);
    dot_text(
        &mut img,
        "DB",
        bx + 3 * s + 6,
        mt + ph / 2 - 3 * s,
        s,
        muted,
    );

    // hidden frames: dotted red outline
    for f in found {
        let xa = ml + (f.start / duration * pw as f64) as i32;
        let xb = ml + (f.end / duration * pw as f64) as i32;
        let ya = mt + row_of(f.high_hz + 100.0, ph as f64, max_hz, log) as i32 - 2;
        let yb = mt + row_of(f.low_hz - 100.0, ph as f64, max_hz, log) as i32 + 2;
        let mut dot = |x: i32, y: i32| {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (px, py) = (x + dx, y + dy);
                    if px >= ml && px < ml + pw && py >= mt && py < mt + ph {
                        img.put_pixel(px as u32, py as u32, Rgb(accent));
                    }
                }
            }
        };
        for x in (xa..=xb).step_by(6) {
            dot(x, ya);
            dot(x, yb);
        }
        for y in (ya..=yb).step_by(6) {
            dot(xa, y);
            dot(xb, y);
        }
    }
    img
}
