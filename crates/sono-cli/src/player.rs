//! The full-screen terminal player.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use clap::ValueEnum;
use ratatui::DefaultTerminal;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use sono_core::audio::is_audio_path;
use sono_core::dsp::{BandMapper, Smoother};
use sono_core::engine::Engine;
use sono_core::library::{self, Track};

use crate::PlayArgs;
use crate::style::{dim, faint, fmt_time, red, rgb};

#[derive(Clone, Copy, ValueEnum, PartialEq, Eq, Debug, Default)]
pub enum View {
    /// A dot matrix
    #[default]
    Dots,
    /// Bars with falling peaks
    Bars,
    /// A scrolling spectrogram
    Spectrogram,
}

impl View {
    fn next(self) -> View {
        match self {
            View::Dots => View::Bars,
            View::Bars => View::Spectrogram,
            View::Spectrogram => View::Dots,
        }
    }
    fn name(self) -> &'static str {
        match self {
            View::Dots => "dots",
            View::Bars => "bars",
            View::Spectrogram => "spectrogram",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Repeat {
    Off,
    All,
    One,
}

const N_FFT: usize = 4096;
const FLOOR_DB: f32 = -72.0;
const SEEK: f64 = 5.0;

struct Session {
    engine: Engine,
    queue: Vec<PathBuf>,
    order: Vec<usize>,
    at: usize,
    current: Option<Track>,
    repeat: Repeat,
    shuffle: bool,
    view: View,
    mapper: Option<BandMapper>,
    smoother: Smoother,
    history: Vec<Vec<f32>>,
    last_col: Instant,
    toast: Option<(String, Instant)>,
    help: bool,
    skipped: Vec<String>,
}

/// Files and folders → a flat, sorted list of audio files.
pub fn expand(inputs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in inputs {
        if p.is_dir() {
            let mut v: Vec<PathBuf> = walk(p);
            v.sort_by_key(|x| x.to_string_lossy().to_lowercase());
            out.extend(v);
        } else {
            out.push(p.clone());
        }
    }
    out
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                v.extend(walk(&p));
            } else if is_audio_path(&p) {
                v.push(p);
            }
        }
    }
    v
}

fn shuffled(n: usize) -> Vec<usize> {
    let mut v: Vec<usize> = (0..n).collect();
    for i in (1..n).rev() {
        let j = (rand_u64() % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
    v
}

fn rand_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(Instant::now().elapsed().as_nanos());
    h.finish()
}

pub fn run(args: PlayArgs) -> Result<()> {
    let queue = expand(&args.files);
    if queue.is_empty() {
        bail!(
            "nothing to play: no audio files found in {}",
            args.files
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    for p in &queue {
        if !p.exists() {
            bail!("no such file: {}", p.display());
        }
    }
    let engine = Engine::new(args.device.as_deref())?;
    engine.set_volume(args.volume.min(100) as f32 / 100.0);
    let order = if args.shuffle {
        shuffled(queue.len())
    } else {
        (0..queue.len()).collect()
    };
    let mut s = Session {
        engine,
        queue,
        order,
        at: 0,
        current: None,
        repeat: Repeat::Off,
        shuffle: args.shuffle,
        view: args.view,
        mapper: None,
        smoother: Smoother::new(1),
        history: Vec::new(),
        last_col: Instant::now(),
        toast: None,
        help: false,
        skipped: Vec::new(),
    };
    let mut term = ratatui::init();
    let result = main_loop(&mut term, &mut s);
    ratatui::restore();
    for k in &s.skipped {
        eprintln!("skipped {k}");
    }
    result
}

impl Session {
    fn toast(&mut self, t: impl Into<String>) {
        self.toast = Some((t.into(), Instant::now()));
    }

    /// Load the track at queue position `at`, skipping unplayable files in `dir` direction.
    fn open(&mut self, term: &mut DefaultTerminal, mut at: usize, dir: isize) -> Result<bool> {
        for _ in 0..self.queue.len() {
            let path = self.queue[self.order[at]].clone();
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            term.draw(|f| {
                let a = f.area();
                draw_loading(f.buffer_mut(), a, &name)
            })?;
            match self.engine.prepare(&path) {
                Ok(p) => {
                    self.engine.load(p, true);
                    self.current = Some(library::read_track(&path));
                    self.at = at;
                    self.history.clear();
                    return Ok(true);
                }
                Err(e) => {
                    self.skipped.push(format!("{name}: {e}"));
                    self.toast(format!("skipped {name}"));
                    let n = self.queue.len() as isize;
                    let next = at as isize + dir;
                    if next < 0 || next >= n {
                        return Ok(false);
                    }
                    at = next as usize;
                }
            }
        }
        Ok(false)
    }

    fn next(&mut self, term: &mut DefaultTerminal, auto: bool) -> Result<bool> {
        if auto && self.repeat == Repeat::One {
            self.engine.play();
            return Ok(true);
        }
        if self.at + 1 < self.queue.len() {
            self.open(term, self.at + 1, 1)
        } else if self.repeat == Repeat::All || !auto {
            if self.repeat == Repeat::All {
                self.open(term, 0, 1)
            } else {
                Ok(true)
            }
        } else {
            Ok(false)
        }
    }
}

fn main_loop(term: &mut DefaultTerminal, s: &mut Session) -> Result<()> {
    if !s.open(term, 0, 1)? {
        bail!("none of these files could be played");
    }
    let mut last = Instant::now();
    loop {
        if event::poll(Duration::from_millis(16))?
            && let Event::Key(k) = event::read()?
            && k.kind != KeyEventKind::Release
            && !handle_key(term, s, k.code, k.modifiers)?
        {
            return Ok(());
        }
        if s.engine.is_finished() && !s.next(term, true)? {
            // end of the queue: stay on the last track, paused, and let the user decide
        }
        if let Some(e) = s.engine.error() {
            bail!("audio device error: {e}");
        }
        let dt = last.elapsed().as_secs_f32();
        last = Instant::now();
        term.draw(|f| {
            let area = f.area();
            draw(f.buffer_mut(), area, s, dt);
        })?;
    }
}

fn handle_key(
    term: &mut DefaultTerminal,
    s: &mut Session,
    code: KeyCode,
    mods: KeyModifiers,
) -> Result<bool> {
    if s.help && matches!(code, KeyCode::Esc | KeyCode::Char('?')) {
        s.help = false;
        return Ok(true);
    }
    match code {
        KeyCode::Char('q') | KeyCode::Esc => return Ok(false),
        KeyCode::Char('c') if mods.contains(KeyModifiers::CONTROL) => return Ok(false),
        KeyCode::Char(' ') => s.engine.toggle(),
        KeyCode::Right => s.engine.seek_by(SEEK),
        KeyCode::Left => s.engine.seek_by(-SEEK),
        KeyCode::Up | KeyCode::Down => {
            let d = if code == KeyCode::Up { 0.05 } else { -0.05 };
            let v = ((s.engine.volume() + d) * 20.0).round() / 20.0;
            s.engine.set_volume(v);
            s.toast(format!("volume {}%", (s.engine.volume() * 100.0).round()));
        }
        KeyCode::Char('n') => {
            s.next(term, false)?;
        }
        KeyCode::Char('p') => {
            if s.engine.position() > 3.0 || s.at == 0 {
                s.engine.seek_to(0.0);
            } else {
                s.open(term, s.at - 1, -1)?;
            }
        }
        KeyCode::Char('v') => {
            s.view = s.view.next();
            s.history.clear();
            s.toast(s.view.name());
        }
        KeyCode::Char('s') => {
            s.shuffle = !s.shuffle;
            let current = s.order[s.at];
            s.order = if s.shuffle {
                shuffled(s.queue.len())
            } else {
                (0..s.queue.len()).collect()
            };
            s.at = s.order.iter().position(|&i| i == current).unwrap_or(0);
            s.toast(if s.shuffle {
                "shuffle on"
            } else {
                "shuffle off"
            });
        }
        KeyCode::Char('r') => {
            s.repeat = match s.repeat {
                Repeat::Off => Repeat::All,
                Repeat::All => Repeat::One,
                Repeat::One => Repeat::Off,
            };
            s.toast(match s.repeat {
                Repeat::Off => "repeat off",
                Repeat::All => "repeat all",
                Repeat::One => "repeat one",
            });
        }
        KeyCode::Char(c @ '0'..='9') => {
            let d = s.engine.duration();
            s.engine.seek_to(d * (c as u8 - b'0') as f64 / 10.0);
        }
        KeyCode::Char('?') => s.help = true,
        _ => {}
    }
    Ok(true)
}

fn put(buf: &mut Buffer, x: u16, y: u16, ch: char, fg: Color) {
    if let Some(c) = buf.cell_mut((x, y)) {
        c.set_char(ch).set_fg(fg);
    }
}

fn draw_loading(buf: &mut Buffer, area: Rect, name: &str) {
    let y = area.y + area.height / 2;
    let text = format!("· · ·  {name}");
    let x = area.x + area.width.saturating_sub(text.chars().count() as u16) / 2;
    buf.set_string(x, y, text, Style::default().fg(dim()));
}

fn draw(buf: &mut Buffer, area: Rect, s: &mut Session, dt: f32) {
    if area.width < 30 || area.height < 10 {
        buf.set_string(
            area.x,
            area.y,
            "make the window larger",
            Style::default().fg(dim()),
        );
        return;
    }
    // layout: 1 margin row, visual, 1 gap, title, subtitle, gap, progress, status
    let x0 = area.x + 3;
    let w = area.width - 6;
    let vis = Rect {
        x: x0,
        y: area.y + 2,
        width: w,
        height: area.height - 9,
    };
    let ty = vis.y + vis.height + 1;

    // header: a single red dot and the word, Nothing-style
    put(buf, x0, area.y, '●', red());
    buf.set_string(
        x0 + 2,
        area.y,
        "SONO",
        Style::default().add_modifier(Modifier::BOLD),
    );
    if let Some((t, at)) = &s.toast
        && at.elapsed() < Duration::from_millis(1400)
    {
        let x = x0 + w - t.chars().count() as u16;
        buf.set_string(x, area.y, t, Style::default().fg(dim()));
    }

    // analysis
    let n_bands = match s.view {
        View::Dots => (w as usize).div_ceil(2),
        View::Bars => (w as usize + 1) / 3,
        View::Spectrogram => vis.height as usize * 2,
    };
    let sr = s.engine.sample_rate;
    if s.mapper.as_ref().is_none_or(|m| m.n_bands != n_bands) {
        s.mapper = Some(BandMapper::new(N_FFT, sr, 30.0, 16000.0, n_bands));
        s.history.clear();
    }
    let frame = s.engine.window(N_FFT);
    let target = s.mapper.as_mut().unwrap().magnitudes(&frame, FLOOR_DB);
    let values = s.smoother.update(&target, dt).to_vec();
    let peaks = s.smoother.peaks.clone();

    match s.view {
        View::Dots => {
            let h = vis.height as usize;
            for (i, (&v, &pk)) in values.iter().zip(&peaks).enumerate() {
                let x = vis.x + (i * 2) as u16;
                if x >= vis.x + vis.width {
                    break;
                }
                let lit = (v * h as f32).round() as usize;
                let peak = ((pk * h as f32).round() as usize).min(h);
                for r in 0..h {
                    let y = vis.y + (h - 1 - r) as u16;
                    if r < lit {
                        let shade = 150 + (105.0 * r as f32 / h as f32) as u8;
                        put(buf, x, y, '●', rgb([shade, shade, shade]));
                    } else if r + 1 == peak && peak > lit && peak > 1 {
                        put(buf, x, y, '●', red());
                    } else {
                        put(buf, x, y, '·', faint());
                    }
                }
            }
        }
        View::Bars => {
            const EIGHTHS: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
            let h = vis.height as f32;
            for (i, (&v, &pk)) in values.iter().zip(&peaks).enumerate() {
                let xb = vis.x + (i * 3) as u16;
                let height = v * h;
                let full = height.floor() as usize;
                let frac = ((height - full as f32) * 8.0) as usize;
                let peak_row = (pk * h).min(h - 1.0) as usize;
                for r in 0..vis.height as usize {
                    let y = vis.y + vis.height - 1 - r as u16;
                    let shade = 120 + (135.0 * r as f32 / h) as u8;
                    let (ch, col) = if r < full {
                        ('█', rgb([shade, shade, shade]))
                    } else if r == full && frac > 0 {
                        (EIGHTHS[frac], rgb([shade, shade, shade]))
                    } else if r == peak_row && peak_row > full {
                        ('▔', red())
                    } else {
                        continue;
                    };
                    for dx in 0..2 {
                        if xb + dx < vis.x + vis.width {
                            put(buf, xb + dx, y, ch, col);
                        }
                    }
                }
            }
        }
        View::Spectrogram => {
            if s.last_col.elapsed() >= Duration::from_millis(33) && s.engine.is_playing() {
                s.history.push(target.clone());
                s.last_col = Instant::now();
                let keep = vis.width as usize;
                if s.history.len() > keep {
                    let drop = s.history.len() - keep;
                    s.history.drain(..drop);
                }
            }
            let rows = vis.height as usize;
            let off = vis.width as usize - s.history.len().min(vis.width as usize);
            for (ci, col) in s.history.iter().enumerate() {
                let x = vis.x + (off + ci) as u16;
                for r in 0..rows {
                    // band index 0 = lowest; screen row 0 = top
                    let hi = col.get(n_bands - 1 - 2 * r).copied().unwrap_or(0.0);
                    let lo = col
                        .get(n_bands.saturating_sub(2 + 2 * r))
                        .copied()
                        .unwrap_or(0.0);
                    if let Some(c) = buf.cell_mut((x, vis.y + r as u16)) {
                        c.set_char('▀')
                            .set_fg(rgb(sono_core::colormap::dark(hi.powf(1.4))))
                            .set_bg(rgb(sono_core::colormap::dark(lo.powf(1.4))));
                    }
                }
            }
        }
    }

    // title block
    let (title, sub) = match &s.current {
        Some(t) => (
            t.title.clone(),
            [t.artist.as_str(), t.album.as_str()]
                .iter()
                .filter(|s| !s.starts_with("Unknown"))
                .cloned()
                .collect::<Vec<_>>()
                .join(" · "),
        ),
        None => (String::new(), String::new()),
    };
    buf.set_string(
        x0,
        ty,
        clip(&title, w as usize),
        Style::default().add_modifier(Modifier::BOLD),
    );
    buf.set_string(
        x0,
        ty + 1,
        clip(&sub, w as usize),
        Style::default().fg(dim()),
    );

    // progress: ━━━━●──────
    let pos = s.engine.position();
    let dur = s.engine.duration().max(0.001);
    let left = fmt_time(pos);
    let right = fmt_time(dur);
    let py = ty + 3;
    let bar_x = x0 + left.len() as u16 + 2;
    let bar_w = w.saturating_sub(left.len() as u16 + right.len() as u16 + 4) as usize;
    buf.set_string(x0, py, &left, Style::default());
    let filled = ((pos / dur).clamp(0.0, 1.0) * bar_w.saturating_sub(1) as f64) as usize;
    for i in 0..bar_w {
        let (ch, col) = if i < filled {
            ('━', Color::Reset)
        } else if i == filled {
            ('●', red())
        } else {
            ('─', faint())
        };
        put(buf, bar_x + i as u16, py, ch, col);
    }
    buf.set_string(
        x0 + w - right.len() as u16,
        py,
        &right,
        Style::default().fg(dim()),
    );

    // status: only what's not default
    let mut bits: Vec<String> = Vec::new();
    if !s.engine.is_playing() {
        bits.push(if s.engine.is_finished() {
            "finished".into()
        } else {
            "paused".into()
        });
    }
    if s.queue.len() > 1 {
        bits.push(format!("{}/{}", s.at + 1, s.queue.len()));
    }
    if s.shuffle {
        bits.push("shuffle".into());
    }
    match s.repeat {
        Repeat::All => bits.push("repeat".into()),
        Repeat::One => bits.push("repeat one".into()),
        Repeat::Off => {}
    }
    buf.set_string(x0, py + 1, bits.join("  ·  "), Style::default().fg(dim()));
    buf.set_string(x0 + w - 6, py + 1, "? keys", Style::default().fg(faint()));

    if s.help {
        draw_help(buf, area);
    }
}

fn clip(s: &str, w: usize) -> String {
    if s.chars().count() <= w {
        s.to_string()
    } else {
        s.chars().take(w.saturating_sub(1)).collect::<String>() + "…"
    }
}

fn draw_help(buf: &mut Buffer, area: Rect) {
    let keys = [
        ("space", "play / pause"),
        ("← →", "seek"),
        ("↑ ↓", "volume"),
        ("0–9", "jump"),
        ("n  p", "next / previous"),
        ("v", "view"),
        ("s", "shuffle"),
        ("r", "repeat"),
        ("q", "quit"),
    ];
    let w = 34u16;
    let h = keys.len() as u16 + 4;
    let r = Rect {
        x: area.x + area.width.saturating_sub(w) / 2,
        y: area.y + area.height.saturating_sub(h) / 2,
        width: w.min(area.width),
        height: h.min(area.height),
    };
    let lines: Vec<Line> = keys
        .iter()
        .map(|(k, d)| {
            Line::from(vec![
                Span::styled(format!("  {k:<8}"), Style::default().fg(red())),
                Span::raw(*d),
            ])
        })
        .collect();
    use ratatui::widgets::Widget;
    Clear.render(r, buf);
    Paragraph::new(lines)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(faint()))
                .padding(ratatui::widgets::Padding::vertical(1)),
        )
        .render(r, buf);
}
