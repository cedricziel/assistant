//! Finds an installed Chromium-based browser.

use std::path::{Path, PathBuf};

const NAMES: [&str; 5] = [
    "google-chrome-stable",
    "google-chrome",
    "chromium",
    "chromium-browser",
    "microsoft-edge",
];

const MACOS_APPS: [&str; 3] = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
];

/// The browser to run: `configured` if it exists, else the first one found in
/// `PATH` or, on macOS, among the installed apps. Always `None` on Windows,
/// where the DevTools pipe is not supported.
pub fn find_browser(configured: Option<&Path>) -> Option<PathBuf> {
    if cfg!(windows) {
        return None;
    }
    if let Some(path) = configured {
        return path.is_file().then(|| path.to_path_buf());
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let apps = if cfg!(target_os = "macos") {
        &MACOS_APPS[..]
    } else {
        &[]
    };
    find_in(std::env::split_paths(&path), apps)
}

fn find_in(dirs: impl Iterator<Item = PathBuf>, apps: &[&str]) -> Option<PathBuf> {
    let dirs: Vec<PathBuf> = dirs.collect();
    NAMES
        .iter()
        .flat_map(|name| dirs.iter().map(move |dir| dir.join(name)))
        .chain(apps.iter().map(PathBuf::from))
        .find(|candidate| candidate.is_file())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn prefers_the_earlier_name_over_the_earlier_directory() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(a.path().join("chromium"), "").unwrap();
        std::fs::write(b.path().join("google-chrome"), "").unwrap();
        let dirs = [a.path().to_path_buf(), b.path().to_path_buf()];
        assert_eq!(
            find_in(dirs.into_iter(), &[]),
            Some(b.path().join("google-chrome"))
        );
        assert_eq!(find_in(std::iter::empty(), &[]), None);
    }

    #[test]
    fn a_configured_browser_that_is_missing_is_not_replaced_by_another() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("my-browser");
        assert_eq!(find_browser(Some(&path)), None);
        std::fs::write(&path, "").unwrap();
        assert_eq!(find_browser(Some(&path)), Some(path));
    }
}
