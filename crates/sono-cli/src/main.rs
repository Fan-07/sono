//! `sono`: the terminal version of Sono. The main thing is the Sono desktop app (app/);
//! this is the same engine without a window: play music, and hide or reveal messages inside it.

mod commands;
mod graph;
mod player;
mod style;

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "sono",
    version,
    about = "Sono for the terminal: play music, and hide encrypted messages inside it that only show up in a spectrogram.\n(The full Sono app is the desktop one; this is its terminal version.)",
    after_help = "Examples:\n  sono ~/Music                         play a folder\n  sono hide song.flac -m \"hello\" --lock  hide an encrypted message\n  sono reveal song.sono.wav            read it back\n  sono graph song.sono.wav             look at it\n\nRun `sono <command> --help` for details.",
    args_conflicts_with_subcommands = true
)]
struct Cli {
    /// Files or folders to play (same as `sono play`)
    files: Vec<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Play files or folders in a full-screen player
    Play(PlayArgs),
    /// Hide a message or file inside a track
    Hide(HideArgs),
    /// Find and read a hidden message
    Reveal(RevealArgs),
    /// List hidden messages in a file without opening them
    Scan { file: PathBuf },
    /// Look at a file's spectrogram, or save it as a PNG
    Graph(GraphArgs),
    /// How much a track can hold
    Capacity {
        file: PathBuf,
        #[arg(long, value_enum, default_value_t = BandArg::High)]
        band: BandArg,
    },
    /// List audio output devices
    Devices,
    /// Update Sono to the newest version
    Update {
        /// Only say whether there's a newer version
        #[arg(long)]
        check: bool,
        /// Reinstall even if this is already the newest version
        #[arg(long)]
        force: bool,
    },
}

#[derive(clap::Args, Default)]
pub struct PlayArgs {
    /// Files or folders
    #[arg(required = true)]
    pub files: Vec<PathBuf>,
    /// Shuffle the queue
    #[arg(short, long)]
    pub shuffle: bool,
    /// Start with this view
    #[arg(long, value_enum, default_value_t = player::View::Dots)]
    pub view: player::View,
    /// Output device (part of its name; see `sono devices`)
    #[arg(short, long)]
    pub device: Option<String>,
    /// Starting volume, 0-100
    #[arg(long, default_value_t = 80)]
    pub volume: u8,
}

#[derive(Clone, Copy, ValueEnum, PartialEq, Eq, Debug)]
pub enum BandArg {
    /// 15–19 kHz: nearly inaudible (default)
    High,
    /// 10–14 kHz: survives lower-quality MP3s
    Mid,
    /// 5–9 kHz: survives almost anything, but you can hear it
    Low,
}

impl BandArg {
    pub fn hz(self) -> f64 {
        match self {
            BandArg::High => 15000.0,
            BandArg::Mid => 10000.0,
            BandArg::Low => 5000.0,
        }
    }
}

#[derive(clap::Args)]
pub struct HideArgs {
    /// The song to hide it in (any format Sono plays)
    pub carrier: PathBuf,
    /// The message
    #[arg(short, long, conflicts_with = "file")]
    pub message: Option<String>,
    /// Hide a file instead of a message
    #[arg(short, long)]
    pub file: Option<PathBuf>,
    /// Encrypt with a passphrase (you'll be asked for it)
    #[arg(short, long)]
    pub lock: bool,
    /// Where to save the result (WAV). Default: <carrier>.sono.wav
    #[arg(short, long)]
    pub out: Option<PathBuf>,
    /// Also write visible text into the spectrogram
    #[arg(long, conflicts_with = "ink_image")]
    pub ink: Option<String>,
    /// Also draw a picture into the spectrogram
    #[arg(long)]
    pub ink_image: Option<PathBuf>,
    /// How loud the hidden tones are
    #[arg(long, value_enum, default_value_t = StrengthArg::Balanced)]
    pub strength: StrengthArg,
    /// Which frequency band carries the data
    #[arg(long, value_enum, default_value_t = BandArg::High)]
    pub band: BandArg,
    /// Write 32-bit float WAV instead of 16-bit
    #[arg(long)]
    pub float: bool,
}

#[derive(Clone, Copy, ValueEnum, PartialEq, Eq, Debug)]
pub enum StrengthArg {
    Subtle,
    Balanced,
    Strong,
}

#[derive(clap::Args)]
pub struct RevealArgs {
    pub file: PathBuf,
    /// Where to save a hidden file (default: its original name, in the current folder)
    #[arg(short, long)]
    pub out: Option<PathBuf>,
}

#[derive(clap::Args)]
pub struct GraphArgs {
    pub file: PathBuf,
    /// Save a PNG instead of opening the viewer
    #[arg(short, long)]
    pub out: Option<PathBuf>,
    /// PNG size, e.g. 1600x900
    #[arg(long, default_value = "1600x900")]
    pub size: String,
    /// Light background for the PNG
    #[arg(long)]
    pub light: bool,
    /// Logarithmic frequency axis
    #[arg(long)]
    pub log: bool,
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.command {
        None if cli.files.is_empty() => {
            use clap::CommandFactory;
            Cli::command().print_help().ok();
            Ok(())
        }
        None => player::run(PlayArgs {
            files: cli.files,
            volume: 80,
            ..Default::default()
        }),
        Some(Command::Play(a)) => player::run(a),
        Some(Command::Hide(a)) => commands::hide(a),
        Some(Command::Reveal(a)) => commands::reveal(a),
        Some(Command::Scan { file }) => commands::scan(&file),
        Some(Command::Graph(a)) => graph::run(a),
        Some(Command::Capacity { file, band }) => commands::capacity(&file, band),
        Some(Command::Devices) => commands::devices(),
        Some(Command::Update { check, force }) => commands::update(check, force),
    };
    if let Err(e) = result {
        eprintln!("{} {e:#}", style::paint_err("sono:"));
        std::process::exit(1);
    }
}
