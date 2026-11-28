# Installer, CI and Releases Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** a Windows installer published as a GitHub Release, versioned automatically on every push to `main`.

**Architecture:** an icon file and a version resource go into the `.exe`; an Inno Setup script packages it;
two GitHub Actions workflows (CI, release) mirror `kalkan-monitor-rs`. The installer is exercised on the
runner before publishing.

**Tech Stack:** Rust (MSVC on CI, gnu locally), `winresource`, Inno Setup 6, GitHub Actions.

**Spec:** docs/superpowers/specs/2026-11-28-installer-release-design.md

## Global Constraints

- Version: `<MAJOR.MINOR from Cargo.toml>.<release workflow run number>`; passed as env `APP_VERSION`.
- Installer name `MchoseAudioSwitcher-Setup-<version>.exe`, output in `target/installer`.
- AppName `MCHOSE V9 PRO Audio Switcher`; per user (no admin); Portuguese (Brazil).
- Autostart: HKCU Run value `MchoseAudioSwitcher` = `"<exe>" --tray`.
- CI builds with `RUSTFLAGS=-C target-feature=+crt-static` and `--locked`.
- UI texts Portuguese, identifiers English; commits without attribution lines.

## Review Focus

1. Upgrade with autostart switched off by the user: it stays off (Task 2).
2. Install or upgrade while the app runs in the tray: it is closed and files are replaced (Task 2).
3. Uninstall: no Run value and no process left; settings kept (Task 2).
4. A build without a resource compiler: local gnu builds warn and succeed, release builds fail (Task 1).
5. A push touching only documentation publishes nothing (Task 3).

---

### Task 1: Icon file and version resource

**Files:** Create `src/ico.rs`, `assets/app.ico`; modify `build.rs`, `Cargo.toml`, `src/main.rs`.

**Interfaces:** Produces `ico::encode(images: &[(u32, Vec<u8>)]) -> Vec<u8>` (RGBA in, `.ico` bytes out),
`ico::SIZES = [16, 20, 24, 32, 48, 64, 256]`, `assets/app.ico`.

- [ ] Test `writes_an_icon_directory`: header `00 00 01 00`, one entry per image, 256 written as 0,
  offsets and lengths consistent, pixels bottom-up BGRA.
- [ ] Test `the_committed_icon_matches_the_drawing`: `assets/app.ico` equals
  `encode(icon::rgba(size, true) for SIZES)` within 1 per byte.
- [ ] Run, watch fail; implement; generate the file with the ignored test `write_app_icon`.
- [ ] `build.rs`: icon and `FileVersion`/`ProductVersion` from `APP_VERSION` (default `CARGO_PKG_VERSION`);
  a resource failure is fatal on MSVC or when `APP_VERSION` is set, otherwise a warning.
- [ ] Verify the release exe's `VersionInfo` and icon locally; commit.

### Task 2: Installer

**Files:** Create `installer/setup.iss`, `installer/build.ps1`, `installer/test.ps1`.

**Interfaces:** `installer/build.ps1 [-Version x.y.z]` builds and packages; `installer/test.ps1 -Setup <path>`
installs, upgrades and uninstalls silently, failing on any broken expectation; it refuses to run outside CI.

- [ ] `test.ps1`: fresh install leaves exe, shortcut and Run value; upgrade with the Run value removed keeps
  it removed; upgrade with a running app succeeds; uninstall removes exe, process and Run value and keeps
  `%APPDATA%` data.
- [ ] `setup.iss` and `build.ps1`; build locally and check the produced file and its version; commit.

### Task 3: Workflows

**Files:** Create `.github/workflows/ci.yml`, `.github/workflows/release.yml`.

- [ ] CI: `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings` on `windows-latest`.
- [ ] Release: `version` → `build` (test, build.ps1, test.ps1, artifact) → `publish` (push only);
  `paths-ignore: ['**.md', 'docs/**']` on push to `main`.
- [ ] Commit. The run on GitHub is the verification (Task 5).

### Task 4: Repository presentation and old script

**Files:** Rewrite `README.md`; create `LICENSE`; delete `troca-audio.ps1`.

- [ ] README: what it does, V9 PRO only, not affiliated with MCHOSE, download and SmartScreen note, usage,
  receiver messages, data folder, building (incl. the local dlltool note), releasing, Slint badge.
- [ ] MIT license; delete the old script and the startup shortcut `Troca Audio Headset.lnk`; commit.

### Task 5: Review and publish

- [ ] Final whole-branch review; fix Critical and Important findings with tests.
- [ ] Fast-forward `main`, make the repository public, push; watch CI and release; download the
  published installer and check its name, version and size.
