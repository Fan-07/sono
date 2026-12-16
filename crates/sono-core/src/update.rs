//! Is there a newer Sono, and how to get it.
//!
//! Asking GitHub uses the system's `curl` (there on every Linux desktop, and on Windows 10
//! and later), so Sono doesn't have to carry its own HTTPS stack just for this.
//! On Linux, updating means running the same one-line installer again (install.sh);
//! on Windows it means running the newest setup .exe.

use std::process::Command;

pub const REPO_URL: &str = "https://github.com/Fan-07/sono";
/// The installer script; running it again updates Sono in place.
pub const INSTALL_SCRIPT_URL: &str = "https://raw.githubusercontent.com/Fan-07/sono/main/install.sh";
/// What a person types to update on Linux.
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
pub fn latest_version() -> Result<String, String> {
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
    let t = (it.next()??, it.next().unwrap_or(Some(0))?, it.next().unwrap_or(Some(0))?);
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
    Command::new(&path).spawn().map_err(|e| format!("couldn't start the installer ({e})"))?;
    Ok(())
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
    c.spawn().map(|_| ()).map_err(|e| format!("couldn't open a browser ({e})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_version_out_of_the_redirect() {
        assert_eq!(version_from_url("https://github.com/Fan-07/sono/releases/tag/v1.3.0\n").as_deref(), Some("1.3.0"));
        assert_eq!(version_from_url("https://github.com/Fan-07/sono/releases/tag/2.0").as_deref(), Some("2.0"));
        // no releases yet: GitHub sends you to the plain releases list
        assert_eq!(version_from_url("https://github.com/Fan-07/sono/releases"), None);
        assert_eq!(version_from_url("https://github.com/Fan-07/sono/releases/tag/nightly"), None);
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
