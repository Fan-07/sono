//! Sono's engine: decoding, analysis, playback, library, and spectrogram steganography.
//! Shared by the `sono` command-line tool and the Sono desktop app.

pub mod audio;
pub mod beat;
pub mod blend;
pub mod dsp;
pub mod font;
pub mod genres;
pub mod stego;
pub mod update;
pub mod radio;
pub mod reach;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("{0}: {1}")]
    Io(String, std::io::Error),
    #[error("can't read {0}")]
    Unsupported(String),
    #[error("audio device: {0}")]
    Device(String),
    #[error("the message needs {needed} bytes but this track holds {capacity}; use a longer track or a shorter message")]
    TooLarge { needed: usize, capacity: usize },
    #[error("no hidden message found")]
    NotFound,
    #[error("this message is locked; it needs its passphrase")]
    NeedsPassphrase,
    #[error("wrong passphrase")]
    WrongPassphrase,
    #[error("a hidden message is here, but it is too damaged to read")]
    Damaged,
    #[error("{0}")]
    Invalid(String),
}
pub mod engine;
pub mod known;
pub mod library;
pub mod long;
pub mod online;
pub mod catalog;
pub mod sources;
pub mod saavn;
pub mod tidal;
pub mod ytm;
pub mod lyrics;
pub mod translate;
pub mod search;
pub mod similar;
pub mod home;
pub mod net;
pub mod colormap;
