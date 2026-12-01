//! Downloads the installer of a release, checks it against what the release
//! announced and starts it.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};

use crate::i18n;
use crate::update::release::{Release, Version};
use crate::win::{hash, http};

/// Every installer file name starts with this; `clean_leftovers` relies on it.
const PREFIX: &str = "MchoseAudioSwitcher-Setup-";
const SUFFIX: &str = ".exe";

/// The largest installer we accept, announced size included.
const MAX_SIZE: u64 = 64 * 1024 * 1024;

/// What the installer is started with: no windows, no restart of Windows, and
/// the app is launched again when it finishes.
pub const INSTALLER_ARGS: [&str; 4] = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELAUNCH=1"];

/// `%TEMP%\MchoseAudioSwitcher-Setup-<version>.exe`.
pub fn installer_path(version: Version) -> PathBuf {
    std::env::temp_dir().join(format!("{PREFIX}{version}{SUFFIX}"))
}

/// Succeeds only when the file has exactly the announced size and the announced
/// SHA-256. A release without a digest cannot be verified, so it fails.
pub fn verify(path: &Path, release: &Release) -> Result<()> {
    let texts = i18n::current();
    let reading = || (texts.reading)(&path.display().to_string());
    let len = fs::metadata(path).with_context(reading)?.len();
    // A real installer is never empty, so an announced size of 0 never matches.
    if len == 0 || len != release.size {
        bail!(texts.installer_size_mismatch);
    }
    let Some(expected) = release.sha256 else {
        bail!(texts.installer_hash_missing);
    };
    if hash::sha256_file(path)? != expected {
        bail!(texts.installer_hash_mismatch);
    }
    Ok(())
}

/// Deletes the installers of earlier updates from `dir`; every other file stays.
pub fn clean_leftovers(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with(PREFIX) && name.ends_with(SUFFIX) && entry.path().is_file() {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Downloads the installer, verifies it and starts it without waiting: the
/// installer kills this process, so it must not be our child in any way that
/// dies with us. A file that fails verification is deleted and never run.
pub fn install(release: &Release, progress: &mut dyn FnMut(u64, u64)) -> Result<()> {
    let texts = i18n::current();
    if release.size == 0 || release.size > MAX_SIZE {
        bail!(texts.installer_size_unacceptable);
    }
    let path = installer_path(release.version);
    http::download(&release.url, &path, progress)?;
    verify_or_delete(&path, release)?;
    run_installer(&path)
}

/// `verify`, deleting the file when it fails so it can never be run; the
/// error is verify's, whether or not the delete worked.
fn verify_or_delete(path: &Path, release: &Release) -> Result<()> {
    let result = verify(path, release);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

fn run_installer(path: &Path) -> Result<()> {
    let mut command = Command::new(path);
    command.args(INSTALLER_ARGS);
    command.creation_flags(DETACHED_PROCESS.0 | CREATE_NEW_PROCESS_GROUP.0);
    // Dropping the `Child` neither waits for it nor kills it.
    command
        .spawn()
        .with_context(|| (i18n::current().starting_installer)(&path.display().to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("mchose-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const CONTENT: &[u8] = b"pretend this is an installer";

    fn release(size: u64, sha256: Option<[u8; 32]>) -> Release {
        Release {
            version: Version(1, 2, 3),
            url: "https://example.invalid/setup.exe".to_string(),
            size,
            sha256,
        }
    }

    /// Writes `content` and returns the path with the hash of what is there.
    fn file_with(tmp: &TempDir, content: &[u8]) -> (PathBuf, [u8; 32]) {
        let path = tmp.0.join("setup.exe");
        fs::write(&path, content).unwrap();
        let digest = hash::sha256_file(&path).unwrap();
        (path, digest)
    }

    /// The whole error chain as text.
    fn why(result: Result<()>) -> String {
        format!("{:#}", result.unwrap_err())
    }

    #[test]
    fn verify_accepts_the_matching_file() {
        let tmp = TempDir::new("install-ok");
        let (path, digest) = file_with(&tmp, CONTENT);
        verify(&path, &release(CONTENT.len() as u64, Some(digest))).unwrap();
    }

    #[test]
    fn verify_rejects_a_wrong_size_a_wrong_hash_and_a_missing_hash() {
        let tmp = TempDir::new("install-bad");
        let (path, digest) = file_with(&tmp, CONTENT);
        let size = CONTENT.len() as u64;
        let texts = i18n::current();

        let wrong_size = why(verify(&path, &release(size + 1, Some(digest))));
        assert!(wrong_size.contains(texts.installer_size_mismatch), "{wrong_size}");

        let zero_size = why(verify(&path, &release(0, Some(digest))));
        assert!(zero_size.contains(texts.installer_size_mismatch), "{zero_size}");

        let mut other = digest;
        other[31] ^= 1;
        let wrong_hash = why(verify(&path, &release(size, Some(other))));
        assert!(wrong_hash.contains(texts.installer_hash_mismatch), "{wrong_hash}");

        let no_hash = why(verify(&path, &release(size, None)));
        assert!(no_hash.contains(texts.installer_hash_missing), "{no_hash}");

        let missing = why(verify(&tmp.0.join("nope.exe"), &release(size, Some(digest))));
        assert!(missing.contains("nope.exe"), "{missing}");
    }

    #[test]
    fn a_file_that_fails_verification_is_deleted() {
        let tmp = TempDir::new("install-delete");
        let (path, mut digest) = file_with(&tmp, CONTENT);
        digest[0] ^= 1;
        let err = why(verify_or_delete(&path, &release(CONTENT.len() as u64, Some(digest))));
        assert!(err.contains(i18n::current().installer_hash_mismatch), "{err}");
        assert!(!path.exists(), "the bad file is gone");
    }

    #[test]
    fn a_file_that_passes_verification_is_kept() {
        let tmp = TempDir::new("install-keep");
        let (path, digest) = file_with(&tmp, CONTENT);
        verify_or_delete(&path, &release(CONTENT.len() as u64, Some(digest))).unwrap();
        assert!(path.exists());
    }

    #[test]
    fn an_html_error_page_is_rejected() {
        let tmp = TempDir::new("install-html");
        let (path, _) = file_with(&tmp, b"<html><body>429 Too Many Requests</body></html>");
        // What the real release announced, none of which the error page matches.
        let release = release(1_234_567, Some([0xab; 32]));
        assert!(verify(&path, &release).is_err());
    }

    #[test]
    fn clean_leftovers_removes_only_installers() {
        let tmp = TempDir::new("install-clean");
        let old = tmp.0.join("MchoseAudioSwitcher-Setup-0.1.0.exe");
        let new = tmp.0.join("MchoseAudioSwitcher-Setup-0.2.0.exe");
        let other = tmp.0.join("outro.txt");
        for file in [&old, &new, &other] {
            fs::write(file, b"x").unwrap();
        }
        clean_leftovers(&tmp.0);
        assert!(!old.exists());
        assert!(!new.exists());
        assert!(other.exists());
    }

    #[test]
    fn installer_args_are_the_ones_the_spec_fixes() {
        assert_eq!(INSTALLER_ARGS, ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELAUNCH=1"]);
    }

    #[test]
    fn the_installer_lives_in_temp_under_a_name_clean_leftovers_knows() {
        let path = installer_path(Version(1, 2, 3));
        assert_eq!(path.parent().unwrap(), std::env::temp_dir());
        assert_eq!(path.file_name().unwrap(), "MchoseAudioSwitcher-Setup-1.2.3.exe");
    }

    #[test]
    fn install_rejects_an_unacceptable_size_before_downloading() {
        let texts = i18n::current();
        let mut called = false;
        let mut progress = |_, _| called = true;
        for size in [0, MAX_SIZE + 1] {
            let err = why(install(&release(size, Some([0; 32])), &mut progress));
            assert!(err.contains(texts.installer_size_unacceptable), "{err}");
        }
        assert!(!called);
    }
}
