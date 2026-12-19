//! Is there a newer Sono, and how to get it.
//!
//! Asking GitHub uses the system's `curl` (there on every Linux desktop, and on Windows 10
//! and later), so Sono doesn't have to carry its own HTTPS stack just for this.
//! On Linux and macOS, updating means running the same one-line installer again (install.sh);
//! on Windows it means running the newest setup .exe.

use std::process::Command;

pub const REPO_URL: &str = "https://github.com/Fan-07/sono";
/// The installer script; running it again updates Sono in place.
pub const INSTALL_SCRIPT_URL: &str =
    "https://raw.githubusercontent.com/Fan-07/sono/main/install.sh";
/// What a person types to update on Linux and macOS.
pub const UPDATE_COMMAND: &str = "sono update";
/// This build's version.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// A `curl` that never flashes a console window on Windows.
pub fn curl() -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// The newest released version, like "1.3.0", asked from GitHub.
///
/// Follows the `releases/latest` redirect instead of calling the GitHub API, which has no
/// rate limit to trip over.
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(unreachable_code))]
pub fn latest_version() -> Result<String, String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    return crate::net::final_url(&format!("{REPO_URL}/releases/latest"), "sono")
        .map_err(|_| "couldn't reach GitHub to check for updates".to_string())
        .and_then(|u| {
            version_from_url(&u).ok_or_else(|| "GitHub answered with something unexpected".into())
        });
    let out = curl()
        .args(["-fsSLI", "--max-time", "15", "-o"])
        .arg(if cfg!(windows) { "NUL" } else { "/dev/null" })
        .args(["-w", "%{url_effective}"])
        .arg(format!("{REPO_URL}/releases/latest"))
        .output()
        .map_err(|e| format!("couldn't run curl to check for updates ({e})"))?;
    if !out.status.success() {
        return Err("couldn't reach GitHub to check for updates".into());
    }
    version_from_url(&String::from_utf8_lossy(&out.stdout))
        .ok_or_else(|| "GitHub answered with something unexpected".into())
}

/// ".../releases/tag/v1.3.0" -> "1.3.0"
pub fn version_from_url(url: &str) -> Option<String> {
    let tag = url.trim().rsplit_once("/tag/")?.1;
    let v = tag.strip_prefix('v').unwrap_or(tag);
    parse(v).map(|_| v.to_string())
}

fn parse(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    let t = (
        it.next()??,
        it.next().unwrap_or(Some(0))?,
        it.next().unwrap_or(Some(0))?,
    );
    it.next().is_none().then_some(t)
}

/// Whether `latest` is a newer version than `current`. Anything unreadable counts as "no".
pub fn is_newer(latest: &str, current: &str) -> bool {
    matches!((parse(latest), parse(current)), (Some(l), Some(c)) if l > c)
}

/// The release's page on GitHub, with its notes and downloads.
pub fn release_page(version: &str) -> String {
    format!("{REPO_URL}/releases/tag/v{version}")
}

/// The Windows installer for a version.
pub fn windows_installer_url(version: &str) -> String {
    format!("{REPO_URL}/releases/download/v{version}/Sono_{version}_x64-setup.exe")
}

/// The Android app for a version: the phone downloads it and asks to install it.
pub fn android_apk_url(version: &str) -> String {
    format!("{REPO_URL}/releases/download/v{version}/Sono-android.apk")
}

/// Phones: whether that version's Android app is up yet. It's attached a few minutes after
/// the release appears (and only once the repository has its signing key), and offering an
/// update that leads to "file not found" would be worse than waiting.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn android_apk_available(version: &str) -> bool {
    crate::net::exists(&android_apk_url(version), "sono")
}

/// Downloads the Windows installer for `version` into the temp folder and starts it.
/// The installer replaces the old version and keeps your settings.
pub fn start_windows_installer(version: &str) -> Result<(), String> {
    let path = std::env::temp_dir().join(format!("Sono_{version}_x64-setup.exe"));
    let ok = curl()
        .args(["-fsSL", "--max-time", "600", "-o"])
        .arg(&path)
        .arg(windows_installer_url(version))
        .status()
        .map_err(|e| format!("couldn't run curl to download the update ({e})"))?
        .success();
    if !ok {
        return Err("couldn't download the update".into());
    }
    Command::new(&path)
        .spawn()
        .map_err(|e| format!("couldn't start the installer ({e})"))?;
    Ok(())
}

/// Whether a program is on PATH.
pub fn on_path(cmd: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

/// Whether Sono was installed into the home folder (the AppImage way), which needs no password
/// to update. install.sh leaves this note behind when it does that.
pub fn is_home_install() -> bool {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share"))
        });
    data.is_some_and(|d| d.join("sono/installed").is_file())
}

/// The shell line that installs `version` with install.sh.
pub fn install_line(version: &str) -> Result<String, String> {
    let fetch = if on_path("curl") {
        "curl -fsSL"
    } else if on_path("wget") {
        "wget -qO-"
    } else {
        return Err("please install curl first".into());
    };
    Ok(format!(
        "{fetch} {INSTALL_SCRIPT_URL} | sh -s -- --version v{version}"
    ))
}

/// A Mac app opened from the Dock or Finder only gets a bare PATH (/usr/bin:/bin:/usr/sbin:/sbin).
/// The installer runs with Homebrew's folders added, so it finds `sono` where it put it.
fn mac_path() -> std::ffi::OsString {
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for d in [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/usr/bin",
        "/bin",
        "/usr/sbin",
        "/sbin",
    ] {
        if !dirs.iter().any(|x| x.as_os_str() == d) {
            dirs.push(d.into());
        }
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// Linux and macOS, from the app: runs install.sh for `version` without a terminal.
/// Linux: updating the system package needs the password, which `pkexec` asks for in a
/// normal pop-up window. macOS: the app sits in a folder you can write to, so no password.
/// Returns once the new version is installed; Sono has to restart to run it.
pub fn run_unix_update(version: &str) -> Result<(), String> {
    let line = install_line(version)?;
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = Command::new("/bin/sh");
        c.args(["-c", &line]).env("PATH", mac_path());
        c
    } else if is_home_install() {
        let mut c = Command::new("sh");
        c.args(["-c", &line]);
        c
    } else if on_path("pkexec") {
        let mut c = Command::new("pkexec");
        c.args(["sh", "-c", &line]);
        c
    } else {
        return Err(format!("run `{UPDATE_COMMAND}` in a terminal to update"));
    };
    let out = cmd
        .output()
        .map_err(|e| format!("couldn't start the update ({e})"))?;
    if out.status.success() {
        return Ok(());
    }
    // pkexec: 126 = the password window was closed, 127 = not allowed
    if matches!(out.status.code(), Some(126 | 127))
        && !is_home_install()
        && !cfg!(target_os = "macos")
    {
        return Err("update cancelled".into());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let last = err
        .lines()
        .rev()
        .map(strip_colors)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    Err(format!(
        "the update didn't finish: {last}. Try `{UPDATE_COMMAND}` in a terminal"
    ))
}

/// Drops terminal colour codes (ESC [ ... m) from a line.
fn strip_colors(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for d in chars.by_ref() {
                if d.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// Opens a web page in the default browser.
pub fn open_in_browser(url: &str) -> Result<(), String> {
    let mut c = if cfg!(windows) {
        let mut c = Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(url);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    c.spawn()
        .map(|_| ())
        .map_err(|e| format!("couldn't open a browser ({e})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_version_out_of_the_redirect() {
        assert_eq!(
            version_from_url("https://github.com/Fan-07/sono/releases/tag/v1.3.0\n").as_deref(),
            Some("1.3.0")
        );
        assert_eq!(
            version_from_url("https://github.com/Fan-07/sono/releases/tag/2.0").as_deref(),
            Some("2.0")
        );
        // no releases yet: GitHub sends you to the plain releases list
        assert_eq!(
            version_from_url("https://github.com/Fan-07/sono/releases"),
            None
        );
        assert_eq!(
            version_from_url("https://github.com/Fan-07/sono/releases/tag/nightly"),
            None
        );
    }

    #[test]
    fn strips_terminal_colours() {
        assert_eq!(
            strip_colors("\u{1b}[1;31msono:\u{1b}[0m no network"),
            "sono: no network"
        );
    }

    #[test]
    fn compares_versions_like_numbers() {
        assert!(is_newer("1.2.1", "1.2.0"));
        assert!(is_newer("1.10.0", "1.9.9"));
        assert!(is_newer("2.0", "1.99.99"));
        assert!(!is_newer("1.2.0", "1.2.0"));
        assert!(!is_newer("1.1.9", "1.2.0"));
        assert!(!is_newer("garbage", "1.2.0"));
        assert!(!is_newer("1.3.0-beta.1", "1.3.0"));
    }
}
