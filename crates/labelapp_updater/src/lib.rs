use async_channel::{Receiver, Sender};
use directories::ProjectDirs;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use thiserror::Error;

pub const GITHUB_RELEASES_PAGE_URL: &str = "https://github.com/flaticols/labelapp/releases";
const LATEST_MANIFEST_URL: &str =
    "https://github.com/flaticols/labelapp/releases/latest/download/latest.json";
const GITHUB_API_LATEST_URL: &str =
    "https://api.github.com/repos/flaticols/labelapp/releases/latest";
const USER_AGENT: &str = "LabelApp-Updater";

#[derive(Debug, Error)]
pub enum UpdaterError {
    #[error("Self-update is only available when running from the packaged LabelApp.app bundle.")]
    NotBundled,
    #[error(
        "LabelApp is running from a translocated read-only location. Move LabelApp.app to /Applications first."
    )]
    AppTranslocated,
    #[error("Network request failed: {0}")]
    Network(String),
    #[error("Invalid update metadata: {0}")]
    Metadata(String),
    #[error("Update verification failed: {0}")]
    Verification(String),
    #[error("Could not stage or install update: {0}")]
    Install(String),
}

/// Metadata describing a newer release available on GitHub Releases.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateRelease {
    pub version: String,
    pub tag: String,
    pub download_url: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub sha256_url: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub html_url: String,
}

/// High-level update lifecycle state mirrored by the GPUI UI.
#[derive(Debug, Clone, PartialEq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available(UpdateRelease),
    Downloading {
        release: UpdateRelease,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    ReadyToRestart {
        release: UpdateRelease,
        staged_app: PathBuf,
        target_app: PathBuf,
    },
    Error(String),
}

impl UpdateStatus {
    pub fn download_fraction(&self) -> Option<f32> {
        match self {
            Self::Downloading {
                downloaded_bytes,
                total_bytes: Some(total),
                ..
            } if *total > 0 => Some((*downloaded_bytes as f32 / *total as f32).clamp(0.0, 1.0)),
            _ => None,
        }
    }
}

/// Events emitted by the background [`UpdaterService`] worker.
#[derive(Debug, Clone, PartialEq)]
pub enum UpdateEvent {
    Checking {
        manual: bool,
    },
    UpToDate {
        current_version: String,
        manual: bool,
    },
    Available {
        release: UpdateRelease,
        manual: bool,
    },
    DownloadProgress {
        release: UpdateRelease,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    ReadyToRestart {
        release: UpdateRelease,
        staged_app: PathBuf,
        target_app: PathBuf,
    },
    Error {
        message: String,
        manual: bool,
    },
}

enum UpdaterCommand {
    Check { manual: bool },
    Download(UpdateRelease),
}

/// Background service for checking, downloading, and verifying GitHub Releases updates.
#[derive(Clone)]
pub struct UpdaterService {
    cmd_tx: mpsc::Sender<UpdaterCommand>,
    pub events_rx: Receiver<UpdateEvent>,
}

impl UpdaterService {
    pub fn spawn() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<UpdaterCommand>();
        let (events_tx, events_rx) = async_channel::unbounded::<UpdateEvent>();

        thread::Builder::new()
            .name("labelapp-updater".into())
            .spawn(move || worker_loop(cmd_rx, events_tx))
            .expect("spawn labelapp-updater worker");

        Self { cmd_tx, events_rx }
    }

    pub fn check_for_updates(&self, manual: bool) {
        let _ = self.cmd_tx.send(UpdaterCommand::Check { manual });
    }

    pub fn download_and_stage(&self, release: UpdateRelease) {
        let _ = self.cmd_tx.send(UpdaterCommand::Download(release));
    }
}

fn worker_loop(cmd_rx: mpsc::Receiver<UpdaterCommand>, events_tx: Sender<UpdateEvent>) {
    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            UpdaterCommand::Check { manual } => {
                let _ = events_tx.send_blocking(UpdateEvent::Checking { manual });
                let current = current_app_version();
                match check_latest_release(&current) {
                    Ok(Some(release)) => {
                        let _ = events_tx.send_blocking(UpdateEvent::Available { release, manual });
                    }
                    Ok(None) => {
                        let _ = events_tx.send_blocking(UpdateEvent::UpToDate {
                            current_version: current,
                            manual,
                        });
                    }
                    Err(err) => {
                        let _ = events_tx.send_blocking(UpdateEvent::Error {
                            message: err.to_string(),
                            manual,
                        });
                    }
                }
            }
            UpdaterCommand::Download(release) => {
                match download_and_stage(&release, &events_tx) {
                    Ok((staged_app, target_app)) => {
                        let _ = events_tx.send_blocking(UpdateEvent::ReadyToRestart {
                            release,
                            staged_app,
                            target_app,
                        });
                    }
                    Err(err) => {
                        let _ = events_tx.send_blocking(UpdateEvent::Error {
                            message: err.to_string(),
                            manual: true,
                        });
                    }
                }
            }
        }
    }
}

/// Resolve the currently running LabelApp version.
///
/// Prefers `CFBundleShortVersionString` from the enclosing `.app/Contents/Info.plist`
/// (which `package-macos.sh` stamps from the release tag), falling back to
/// `CARGO_PKG_VERSION` for unbundled CLI/source builds.
pub fn current_app_version() -> String {
    if let Ok(exe) = std::env::current_exe()
        && let Some(bundle) = app_bundle_from_exe(&exe)
    {
        let plist_path = bundle.join("Contents").join("Info.plist");
        if let Ok(xml) = fs::read_to_string(plist_path)
            && let Some(version) = parse_plist_short_version(&xml)
        {
            return version;
        }
    }
    env!("CARGO_PKG_VERSION").to_string()
}

/// Returns the installed `.app` bundle path when running from a packaged macOS bundle.
pub fn detect_installed_app_bundle() -> Result<PathBuf, UpdaterError> {
    let exe = std::env::current_exe().map_err(|_| UpdaterError::NotBundled)?;
    let bundle = app_bundle_from_exe(&exe).ok_or(UpdaterError::NotBundled)?;
    if bundle.to_string_lossy().contains("/AppTranslocation/") {
        return Err(UpdaterError::AppTranslocated);
    }
    Ok(bundle)
}

fn app_bundle_from_exe(exe: &Path) -> Option<PathBuf> {
    let macos_dir = exe.parent()?;
    if macos_dir.file_name()?.to_str()? != "MacOS" {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if contents_dir.file_name()?.to_str()? != "Contents" {
        return None;
    }
    let app_dir = contents_dir.parent()?;
    if app_dir.extension()?.to_str()? != "app" {
        return None;
    }
    Some(app_dir.to_path_buf())
}

fn parse_plist_short_version(xml: &str) -> Option<String> {
    let key_idx = xml.find("<key>CFBundleShortVersionString</key>")?;
    let after_key = &xml[key_idx..];
    let open = after_key.find("<string>")?;
    let rest = &after_key[open + "<string>".len()..];
    let close = rest.find("</string>")?;
    let value = rest[..close].trim();
    (!value.is_empty() && !value.contains("__SHORT_VERSION__")).then(|| value.to_string())
}

/// Query GitHub Releases for a version newer than `current_version`.
pub fn check_latest_release(current_version: &str) -> Result<Option<UpdateRelease>, UpdaterError> {
    let release = match fetch_text(LATEST_MANIFEST_URL, false) {
        Ok(json) => parse_latest_manifest(&json)?,
        Err(manifest_err) => {
            log::debug!("latest.json unavailable ({manifest_err}), falling back to GitHub API");
            let json = fetch_text(GITHUB_API_LATEST_URL, true)?;
            parse_github_release_json(&json)?
        }
    };

    if is_newer_version(current_version, &release.version)? {
        Ok(Some(release))
    } else {
        Ok(None)
    }
}

pub fn is_newer_version(current: &str, candidate: &str) -> Result<bool, UpdaterError> {
    let cur = Version::parse(current.trim().trim_start_matches('v'))
        .map_err(|err| UpdaterError::Metadata(format!("invalid current version '{current}': {err}")))?;
    let cand = Version::parse(candidate.trim().trim_start_matches('v')).map_err(|err| {
        UpdaterError::Metadata(format!("invalid release version '{candidate}': {err}"))
    })?;
    Ok(cand > cur)
}

#[derive(Deserialize)]
struct LatestManifest {
    version: String,
    #[serde(default)]
    tag: Option<String>,
    download_url: String,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    sha256_url: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
}

fn parse_latest_manifest(raw: &str) -> Result<UpdateRelease, UpdaterError> {
    let manifest: LatestManifest = serde_json::from_str(raw)
        .map_err(|err| UpdaterError::Metadata(format!("invalid latest.json: {err}")))?;
    let version = manifest.version.trim().trim_start_matches('v').to_string();
    if version.is_empty() || manifest.download_url.trim().is_empty() {
        return Err(UpdaterError::Metadata(
            "latest.json missing version or download_url".into(),
        ));
    }
    let tag = manifest.tag.unwrap_or_else(|| format!("v{version}"));
    let html_url = manifest
        .html_url
        .unwrap_or_else(|| format!("{GITHUB_RELEASES_PAGE_URL}/tag/{tag}"));
    Ok(UpdateRelease {
        version,
        tag,
        download_url: manifest.download_url,
        sha256: manifest.sha256,
        sha256_url: manifest.sha256_url,
        notes: manifest.notes,
        html_url,
    })
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

fn parse_github_release_json(raw: &str) -> Result<UpdateRelease, UpdaterError> {
    let gh: GitHubRelease = serde_json::from_str(raw)
        .map_err(|err| UpdaterError::Metadata(format!("invalid GitHub release JSON: {err}")))?;
    let version = gh.tag_name.trim().trim_start_matches('v').to_string();
    if version.is_empty() {
        return Err(UpdaterError::Metadata("GitHub release has empty tag".into()));
    }

    // Prefer the notarized .app.zip for fast extraction; fall back to .dmg.
    let app_zip = gh
        .assets
        .iter()
        .find(|asset| asset.name.ends_with(".app.zip") || asset.name.ends_with(".zip"));
    let dmg = gh
        .assets
        .iter()
        .find(|asset| asset.name.ends_with(".dmg"));
    let primary = app_zip.or(dmg).ok_or_else(|| {
        UpdaterError::Metadata(format!(
            "release {} has no macOS .app.zip or .dmg asset",
            gh.tag_name
        ))
    })?;

    let sha_name = format!("{}.sha256", primary.name);
    let sha256_url = gh
        .assets
        .iter()
        .find(|asset| asset.name == sha_name)
        .map(|asset| asset.browser_download_url.clone());

    let html_url = if gh.html_url.is_empty() {
        format!("{GITHUB_RELEASES_PAGE_URL}/tag/{}", gh.tag_name)
    } else {
        gh.html_url
    };

    Ok(UpdateRelease {
        version,
        tag: gh.tag_name,
        download_url: primary.browser_download_url.clone(),
        sha256: None,
        sha256_url,
        notes: gh.body,
        html_url,
    })
}

fn fetch_text(url: &str, github_api: bool) -> Result<String, UpdaterError> {
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args([
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--max-time",
        "15",
        "--user-agent",
        USER_AGENT,
    ]);
    if github_api {
        cmd.args(["--header", "Accept: application/vnd.github+json"]);
    }
    cmd.arg(url);

    let output = cmd
        .output()
        .map_err(|err| UpdaterError::Network(format!("failed to invoke curl: {err}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(UpdaterError::Network(if stderr.is_empty() {
            format!("curl exited with status {}", output.status)
        } else {
            stderr
        }));
    }
    String::from_utf8(output.stdout)
        .map_err(|err| UpdaterError::Metadata(format!("non-UTF-8 response: {err}")))
}

fn probe_content_length(url: &str) -> Option<u64> {
    let output = Command::new("/usr/bin/curl")
        .args([
            "--silent",
            "--head",
            "--location",
            "--max-time",
            "10",
            "--user-agent",
            USER_AGENT,
            url,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let headers = String::from_utf8_lossy(&output.stdout);
    headers
        .lines()
        .filter_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.trim().eq_ignore_ascii_case("content-length") {
                value.trim().parse::<u64>().ok()
            } else {
                None
            }
        })
        .next_back()
}

fn staging_root() -> Result<PathBuf, UpdaterError> {
    let dirs = ProjectDirs::from("dev", "labelapp", "labelapp")
        .ok_or_else(|| UpdaterError::Install("cannot resolve user cache directory".into()))?;
    Ok(dirs.cache_dir().join("updates"))
}

fn download_and_stage(
    release: &UpdateRelease,
    events_tx: &Sender<UpdateEvent>,
) -> Result<(PathBuf, PathBuf), UpdaterError> {
    let target_app = detect_installed_app_bundle()?;

    let version_dir = staging_root()?.join(&release.version);
    if version_dir.exists() {
        let _ = fs::remove_dir_all(&version_dir);
    }
    fs::create_dir_all(&version_dir)
        .map_err(|err| UpdaterError::Install(format!("cannot create staging directory: {err}")))?;

    let is_dmg = release.download_url.ends_with(".dmg");
    let archive_name = if is_dmg {
        format!("LabelApp-{}.dmg", release.version)
    } else {
        format!("LabelApp-{}.app.zip", release.version)
    };
    let archive_part = version_dir.join(format!("{archive_name}.part"));
    let archive_path = version_dir.join(&archive_name);

    let total_bytes = probe_content_length(&release.download_url);
    let _ = events_tx.send_blocking(UpdateEvent::DownloadProgress {
        release: release.clone(),
        downloaded_bytes: 0,
        total_bytes,
    });

    let mut child = Command::new("/usr/bin/curl")
        .args([
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--max-time",
            "300",
            "--user-agent",
            USER_AGENT,
            "--output",
        ])
        .arg(&archive_part)
        .arg(&release.download_url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| UpdaterError::Network(format!("failed to start curl: {err}")))?;

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let mut stderr = String::new();
                    if let Some(mut err_pipe) = child.stderr.take() {
                        let _ = err_pipe.read_to_string(&mut stderr);
                    }
                    let msg = stderr.trim();
                    return Err(UpdaterError::Network(if msg.is_empty() {
                        format!("download failed with status {status}")
                    } else {
                        msg.to_string()
                    }));
                }
                break;
            }
            Ok(None) => {
                let downloaded_bytes = fs::metadata(&archive_part).map(|m| m.len()).unwrap_or(0);
                let _ = events_tx.send_blocking(UpdateEvent::DownloadProgress {
                    release: release.clone(),
                    downloaded_bytes,
                    total_bytes,
                });
                thread::sleep(Duration::from_millis(120));
            }
            Err(err) => {
                return Err(UpdaterError::Network(format!(
                    "failed waiting for curl: {err}"
                )));
            }
        }
    }

    fs::rename(&archive_part, &archive_path)
        .map_err(|err| UpdaterError::Install(format!("cannot finalize archive: {err}")))?;

    let final_size = fs::metadata(&archive_path).map(|m| m.len()).unwrap_or(0);
    let _ = events_tx.send_blocking(UpdateEvent::DownloadProgress {
        release: release.clone(),
        downloaded_bytes: final_size,
        total_bytes: total_bytes.or(Some(final_size)),
    });

    let expected_sha = if let Some(sha) = release.sha256.as_ref() {
        Some(parse_sha256_text(sha)?)
    } else if let Some(sha_url) = release.sha256_url.as_ref() {
        let raw = fetch_text(sha_url, false)?;
        Some(parse_sha256_text(&raw)?)
    } else {
        None
    };

    if let Some(expected) = expected_sha {
        verify_sha256_file(&archive_path, &expected)?;
    }

    let extract_dir = version_dir.join("extracted");
    fs::create_dir_all(&extract_dir)
        .map_err(|err| UpdaterError::Install(format!("cannot create extract directory: {err}")))?;

    if is_dmg {
        extract_app_from_dmg(&archive_path, &extract_dir)?;
    } else {
        extract_app_from_zip(&archive_path, &extract_dir)?;
    }

    let staged_app = find_app_bundle(&extract_dir).ok_or_else(|| {
        UpdaterError::Install("extracted archive did not contain LabelApp.app".into())
    })?;

    // Clear quarantine attribute if present, then strictly verify macOS signature.
    let _ = Command::new("/usr/bin/xattr")
        .args(["-dr", "com.apple.quarantine"])
        .arg(&staged_app)
        .status();

    let verify = Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(&staged_app)
        .output()
        .map_err(|err| UpdaterError::Verification(format!("codesign check failed: {err}")))?;
    if !verify.status.success() {
        let stderr = String::from_utf8_lossy(&verify.stderr).trim().to_string();
        return Err(UpdaterError::Verification(if stderr.is_empty() {
            "downloaded bundle failed codesign verification".into()
        } else {
            stderr
        }));
    }

    let _ = fs::remove_file(&archive_path);
    Ok((staged_app, target_app))
}

fn extract_app_from_zip(zip_path: &Path, extract_dir: &Path) -> Result<(), UpdaterError> {
    let output = Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(zip_path)
        .arg(extract_dir)
        .output()
        .map_err(|err| UpdaterError::Install(format!("failed to invoke ditto: {err}")))?;
    if !output.status.success() {
        return Err(UpdaterError::Install(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(())
}

fn extract_app_from_dmg(dmg_path: &Path, extract_dir: &Path) -> Result<(), UpdaterError> {
    let mount_point = extract_dir.join("mnt");
    fs::create_dir_all(&mount_point)
        .map_err(|err| UpdaterError::Install(format!("cannot create dmg mount dir: {err}")))?;

    let attach = Command::new("/usr/bin/hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
        .arg(&mount_point)
        .arg(dmg_path)
        .output()
        .map_err(|err| UpdaterError::Install(format!("failed to run hdiutil attach: {err}")))?;
    if !attach.status.success() {
        return Err(UpdaterError::Install(
            String::from_utf8_lossy(&attach.stderr).trim().to_string(),
        ));
    }

    let copy_res = (|| {
        let mounted_app = find_app_bundle(&mount_point).ok_or_else(|| {
            UpdaterError::Install("mounted DMG did not contain LabelApp.app".into())
        })?;
        let dest_app = extract_dir.join("LabelApp.app");
        let output = Command::new("/usr/bin/ditto")
            .arg(&mounted_app)
            .arg(&dest_app)
            .output()
            .map_err(|err| UpdaterError::Install(format!("failed to copy app from DMG: {err}")))?;
        if !output.status.success() {
            return Err(UpdaterError::Install(
                String::from_utf8_lossy(&output.stderr).trim().to_string(),
            ));
        }
        Ok(())
    })();

    let _ = Command::new("/usr/bin/hdiutil")
        .args(["detach", "-force"])
        .arg(&mount_point)
        .status();
    let _ = fs::remove_dir(&mount_point);

    copy_res
}

fn find_app_bundle(dir: &Path) -> Option<PathBuf> {
    let preferred = dir.join("LabelApp.app");
    if preferred.is_dir() {
        return Some(preferred);
    }
    fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.is_dir() && path.extension().and_then(|e| e.to_str()) == Some("app"))
}

pub fn parse_sha256_text(raw: &str) -> Result<String, UpdaterError> {
    let token = raw
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(token)
    } else {
        Err(UpdaterError::Verification(format!(
            "invalid SHA-256 digest '{raw}'"
        )))
    }
}

pub fn verify_sha256_file(path: &Path, expected_hex: &str) -> Result<(), UpdaterError> {
    let mut file = File::open(path)
        .map_err(|err| UpdaterError::Verification(format!("cannot open {}: {err}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|err| UpdaterError::Verification(format!("read failed: {err}")))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual = format!("{:x}", hasher.finalize());
    if actual != expected_hex.to_ascii_lowercase() {
        return Err(UpdaterError::Verification(format!(
            "SHA-256 mismatch (expected {expected_hex}, got {actual})"
        )));
    }
    Ok(())
}

/// Spawn the staged bundle's `apply-update` helper detached so the running process can quit.
pub fn spawn_apply_and_restart(staged_app: &Path, target_app: &Path) -> Result<(), UpdaterError> {
    let staged_exe = staged_app.join("Contents").join("MacOS").join("labelapp");
    if !staged_exe.is_file() {
        return Err(UpdaterError::Install(format!(
            "staged executable missing at {}",
            staged_exe.display()
        )));
    }

    let pid = std::process::id().to_string();
    Command::new(&staged_exe)
        .args(["apply-update", "--pid", &pid, "--source"])
        .arg(staged_app)
        .arg("--target")
        .arg(target_app)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| UpdaterError::Install(format!("failed to launch update helper: {err}")))?;

    Ok(())
}

/// Wait for `pid` to exit, atomically swap `source` into `target`, and relaunch via `open -n`.
pub fn apply_staged_update(pid: u32, source: &Path, target: &Path) -> Result<(), UpdaterError> {
    wait_for_pid_exit(pid, Duration::from_secs(15));

    if !source.is_dir() {
        return Err(UpdaterError::Install(format!(
            "staged bundle missing at {}",
            source.display()
        )));
    }

    let parent = target.parent().ok_or_else(|| {
        UpdaterError::Install(format!("invalid target bundle path: {}", target.display()))
    })?;
    let backup = parent.join(format!(
        ".{}.backup",
        target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("LabelApp.app")
    ));
    if backup.exists() {
        let _ = fs::remove_dir_all(&backup);
    }

    let had_target = target.exists();
    if had_target {
        fs::rename(target, &backup).map_err(|err| {
            UpdaterError::Install(format!(
                "cannot replace {} ({err}). You may need administrator permissions.",
                target.display()
            ))
        })?;
    }

    let install_result = if fs::rename(source, target).is_ok() {
        Ok(())
    } else {
        let output = Command::new("/usr/bin/ditto")
            .arg(source)
            .arg(target)
            .output()
            .map_err(|err| UpdaterError::Install(format!("ditto failed: {err}")))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(UpdaterError::Install(
                String::from_utf8_lossy(&output.stderr).trim().to_string(),
            ))
        }
    };

    if let Err(err) = install_result {
        if had_target && !target.exists() && backup.exists() {
            let _ = fs::rename(&backup, target);
        }
        return Err(err);
    }

    if backup.exists() {
        let _ = fs::remove_dir_all(&backup);
    }
    if let Some(extract_dir) = source.parent()
        && let Some(version_dir) = extract_dir.parent()
    {
        let _ = fs::remove_dir_all(version_dir);
    }

    let open_status = Command::new("/usr/bin/open")
        .arg("-n")
        .arg(target)
        .status()
        .map_err(|err| UpdaterError::Install(format!("failed to relaunch app: {err}")))?;
    if !open_status.success() {
        return Err(UpdaterError::Install(format!(
            "open exited with status {open_status}"
        )));
    }

    Ok(())
}

fn wait_for_pid_exit(pid: u32, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    let pid_arg = pid.to_string();
    while Instant::now() < deadline {
        let running = Command::new("/bin/ps")
            .args(["-p", &pid_arg, "-o", "pid="])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .map(|out| out.status.success() && !String::from_utf8_lossy(&out.stdout).trim().is_empty())
            .unwrap_or(false);
        if !running {
            break;
        }
        thread::sleep(Duration::from_millis(60));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cf_bundle_short_version_string() {
        let plist = r#"
            <dict>
                <key>CFBundleName</key>
                <string>LabelApp</string>
                <key>CFBundleShortVersionString</key>
                <string>0.2.0</string>
            </dict>
        "#;
        assert_eq!(parse_plist_short_version(plist).as_deref(), Some("0.2.0"));

        let unexpanded = "<key>CFBundleShortVersionString</key><string>__SHORT_VERSION__</string>";
        assert_eq!(parse_plist_short_version(unexpanded), None);
    }

    #[test]
    fn detects_app_bundle_from_executable_path() {
        let bundle = app_bundle_from_exe(Path::new(
            "/Applications/LabelApp.app/Contents/MacOS/labelapp",
        ));
        assert_eq!(bundle, Some(PathBuf::from("/Applications/LabelApp.app")));
        assert_eq!(
            app_bundle_from_exe(Path::new("/Users/dev/target/debug/labelapp")),
            None
        );
    }

    #[test]
    fn compares_semver_versions_with_optional_v_prefix() {
        assert!(is_newer_version("0.1.0", "0.2.0").unwrap());
        assert!(is_newer_version("v0.1.0", "v0.1.1").unwrap());
        assert!(!is_newer_version("0.2.0", "0.2.0").unwrap());
        assert!(!is_newer_version("0.2.0", "0.2.0-beta.1").unwrap());
    }

    #[test]
    fn parses_github_release_preferring_app_zip_over_dmg() {
        let json = r#"{
            "tag_name": "v0.2.0",
            "html_url": "https://github.com/flaticols/labelapp/releases/tag/v0.2.0",
            "body": "Release notes",
            "assets": [
                {
                    "name": "LabelApp-0.2.0.dmg",
                    "browser_download_url": "https://example.com/LabelApp-0.2.0.dmg"
                },
                {
                    "name": "LabelApp-0.2.0.app.zip",
                    "browser_download_url": "https://example.com/LabelApp-0.2.0.app.zip"
                },
                {
                    "name": "LabelApp-0.2.0.app.zip.sha256",
                    "browser_download_url": "https://example.com/LabelApp-0.2.0.app.zip.sha256"
                }
            ]
        }"#;
        let parsed = parse_github_release_json(json).unwrap();
        assert_eq!(parsed.version, "0.2.0");
        assert_eq!(parsed.tag, "v0.2.0");
        assert_eq!(
            parsed.download_url,
            "https://example.com/LabelApp-0.2.0.app.zip"
        );
        assert_eq!(
            parsed.sha256_url.as_deref(),
            Some("https://example.com/LabelApp-0.2.0.app.zip.sha256")
        );
    }

    #[test]
    fn parses_latest_manifest_json() {
        let json = r#"{
            "version": "0.2.0",
            "tag": "v0.2.0",
            "download_url": "https://example.com/LabelApp-0.2.0.app.zip",
            "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        }"#;
        let parsed = parse_latest_manifest(json).unwrap();
        assert_eq!(parsed.version, "0.2.0");
        assert_eq!(parsed.tag, "v0.2.0");
        assert!(parsed.sha256.is_some());
    }

    #[test]
    fn verifies_sha256_file_and_rejects_mismatch() {
        let dir = std::env::temp_dir().join(format!("labelapp_upd_test_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("payload.bin");
        fs::write(&file, b"").unwrap();
        let empty_sha = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        verify_sha256_file(&file, empty_sha).unwrap();
        assert!(
            verify_sha256_file(
                &file,
                "0000000000000000000000000000000000000000000000000000000000000000"
            )
            .is_err()
        );
        let _ = fs::remove_dir_all(dir);
    }
}
