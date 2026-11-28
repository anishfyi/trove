//! Native desktop launcher and runtime manager for Trove across Linux, Windows, and macOS.
//!
//! Responsibilities:
//! - Resolve platform-native application data directories (`XDG_DATA_HOME`, `%APPDATA%`,
//!   `~/Library/Application Support`).
//! - Manage single-instance lockfiles, daemon PID discovery, and `desktop-config.json`.
//! - Probe an existing local `trove serve` daemon via a lightweight `std::net::TcpStream`
//!   HTTP `GET /api/health` check, or spawn and wait for the companion daemon.
//! - Build and spawn native frameless desktop app-window commands (`--app=<url>`) for
//!   Linux, Windows, and macOS with safe browser fallbacks.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use trove_memory::{HealthStatus as VaultHealth, MemoryStore};

/// Default loopback host used by the local Trove daemon.
pub const DEFAULT_BIND_HOST: &str = "127.0.0.1";

/// Default loopback port used by the local Trove daemon and Studio HQ.
pub const DEFAULT_PORT: u16 = 7370;

/// Desktop application identifier used on Linux (`--class`) and installers.
pub const APP_ID: &str = "co.velofy.trove";

/// Target desktop operating system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Linux,
    Windows,
    MacOs,
}

impl Platform {
    /// Detect the host platform at compile time.
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }

    /// Name of the companion `trove` executable for this platform.
    pub fn trove_binary_name(self) -> &'static str {
        match self {
            Self::Windows => "trove.exe",
            Self::Linux | Self::MacOs => "trove",
        }
    }
}

/// Environment lookup abstraction so path resolution can be unit-tested cleanly.
pub trait EnvSource {
    fn get_var(&self, key: &str) -> Option<String>;
}

/// Process environment backed by `std::env::var`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ProcessEnv;

impl EnvSource for ProcessEnv {
    fn get_var(&self, key: &str) -> Option<String> {
        std::env::var(key).ok().filter(|v| !v.trim().is_empty())
    }
}

/// In-memory environment map for deterministic testing.
#[derive(Debug, Default, Clone)]
pub struct MapEnv(pub HashMap<String, String>);

impl MapEnv {
    pub fn from_pairs<K: Into<String>, V: Into<String>>(
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        Self(
            pairs
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        )
    }
}

impl EnvSource for MapEnv {
    fn get_var(&self, key: &str) -> Option<String> {
        self.0.get(key).filter(|v| !v.trim().is_empty()).cloned()
    }
}

/// Resolved platform-native file locations for Trove Desktop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub config_path: PathBuf,
    pub db_path: PathBuf,
    pub lock_path: PathBuf,
    pub pid_path: PathBuf,
    pub browser_profile_dir: PathBuf,
}

impl AppPaths {
    /// Resolve application paths for the current OS using process environment variables.
    pub fn resolve() -> Result<Self> {
        Self::resolve_for(Platform::current(), &ProcessEnv)
    }

    /// Resolve application paths for a specific platform and environment source.
    pub fn resolve_for(platform: Platform, env: &impl EnvSource) -> Result<Self> {
        let data_dir = resolve_data_dir(platform, env)?;
        Ok(Self::from_data_dir(data_dir))
    }

    /// Derive all standard paths from a root data directory.
    pub fn from_data_dir(data_dir: PathBuf) -> Self {
        let config_path = data_dir.join("desktop-config.json");
        let db_path = data_dir.join("trove.db");
        let lock_path = data_dir.join("trove-desktop.lock");
        let pid_path = data_dir.join("trove-daemon.pid");
        let browser_profile_dir = data_dir.join("app-profile");
        Self {
            data_dir,
            config_path,
            db_path,
            lock_path,
            pid_path,
            browser_profile_dir,
        }
    }

    /// Ensure the root data directory exists on disk.
    pub fn ensure_dirs(&self) -> Result<()> {
        fs::create_dir_all(&self.data_dir).with_context(|| {
            format!(
                "failed to create Trove data directory at {}",
                self.data_dir.display()
            )
        })
    }
}

/// Resolve the canonical platform data directory:
/// - Linux: `$XDG_DATA_HOME/trove` or `~/.local/share/trove`
/// - Windows: `%APPDATA%\Trove` (fallback `%USERPROFILE%\AppData\Roaming\Trove`)
/// - macOS: `~/Library/Application Support/Trove`
pub fn resolve_data_dir(platform: Platform, env: &impl EnvSource) -> Result<PathBuf> {
    match platform {
        Platform::Linux => {
            if let Some(xdg) = env.get_var("XDG_DATA_HOME") {
                return Ok(PathBuf::from(xdg).join("trove"));
            }
            let home = env
                .get_var("HOME")
                .ok_or_else(|| anyhow!("neither XDG_DATA_HOME nor HOME is set on Linux"))?;
            Ok(PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("trove"))
        }
        Platform::Windows => {
            if let Some(appdata) = env.get_var("APPDATA") {
                return Ok(join_windows_path(&appdata, &["Trove"]));
            }
            if let Some(user_profile) = env.get_var("USERPROFILE") {
                return Ok(join_windows_path(
                    &user_profile,
                    &["AppData", "Roaming", "Trove"],
                ));
            }
            bail!("neither APPDATA nor USERPROFILE is set on Windows");
        }
        Platform::MacOs => {
            let home = env
                .get_var("HOME")
                .ok_or_else(|| anyhow!("HOME is not set on macOS"))?;
            Ok(PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Trove"))
        }
    }
}

/// Join path components while preserving Windows backslash semantics when running on non-Windows hosts
/// during cross-platform tests or path formatting.
fn join_windows_path(base: &str, segments: &[&str]) -> PathBuf {
    let mut joined = base.trim_end_matches(['\\', '/']).to_string();
    let sep = if base.contains('\\') || cfg!(target_os = "windows") {
        '\\'
    } else {
        std::path::MAIN_SEPARATOR
    };
    for seg in segments {
        joined.push(sep);
        joined.push_str(seg);
    }
    PathBuf::from(joined)
}

/// UI surface theme preference persisted in `desktop-config.json`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DesktopTheme {
    #[default]
    System,
    Paper,
    Ink,
}

impl std::str::FromStr for DesktopTheme {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "system" => Ok(Self::System),
            "paper" | "light" => Ok(Self::Paper),
            "ink" | "dark" => Ok(Self::Ink),
            other => bail!("unsupported theme '{other}' (expected: system, paper, ink)"),
        }
    }
}

/// Persistent configuration stored at `<data_dir>/desktop-config.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopConfig {
    pub bind_host: String,
    pub port: u16,
    pub theme: DesktopTheme,
    pub auto_launch: bool,
    pub sync_server_url: Option<String>,
    pub db_path: Option<PathBuf>,
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            bind_host: DEFAULT_BIND_HOST.to_string(),
            port: DEFAULT_PORT,
            theme: DesktopTheme::System,
            auto_launch: false,
            sync_server_url: None,
            db_path: None,
        }
    }
}

impl DesktopConfig {
    /// Load `desktop-config.json` if present, or return defaults when missing.
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)
            .with_context(|| format!("failed to read desktop config from {}", path.display()))?;
        let cfg: Self = serde_json::from_str(&raw)
            .with_context(|| format!("failed to parse desktop config at {}", path.display()))?;
        Ok(cfg)
    }

    /// Persist configuration atomically to `path` (temp file + rename).
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("failed to create config directory {}", parent.display())
            })?;
        }
        let payload =
            serde_json::to_string_pretty(self).context("failed to serialize desktop config")?;
        let tmp_path = path.with_extension(format!("json.tmp.{}", std::process::id()));
        {
            let mut file = fs::File::create(&tmp_path).with_context(|| {
                format!("failed to create temporary config {}", tmp_path.display())
            })?;
            file.write_all(payload.as_bytes())?;
            file.write_all(b"\n")?;
            file.sync_all()?;
        }
        fs::rename(&tmp_path, path).with_context(|| {
            format!(
                "failed to replace desktop config {} with {}",
                path.display(),
                tmp_path.display()
            )
        })?;
        Ok(())
    }

    /// `host:port` bind address string.
    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.bind_host, self.port)
    }

    /// Base HTTP URL of the local daemon.
    pub fn base_url(&self) -> String {
        format!("http://{}:{}", self.bind_host, self.port)
    }

    /// Studio HQ web app URL served by `trove-server`.
    pub fn studio_url(&self) -> String {
        format!("{}/app/", self.base_url())
    }

    /// Resolve effective database path (config override or platform default).
    pub fn effective_db_path(&self, paths: &AppPaths) -> PathBuf {
        self.db_path
            .clone()
            .unwrap_or_else(|| paths.db_path.clone())
    }
}

/// Metadata written inside the single-instance lockfile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceRecord {
    pub pid: u32,
    pub port: u16,
    pub db_path: PathBuf,
    pub started_at_unix: u64,
}

impl InstanceRecord {
    pub fn current(port: u16, db_path: PathBuf) -> Self {
        let started_at_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self {
            pid: std::process::id(),
            port,
            db_path,
            started_at_unix,
        }
    }
}

/// Outcome of trying to acquire the desktop single-instance lockfile.
#[derive(Debug)]
pub enum LockAcquisition {
    /// Lock acquired for the current process. Dropping `InstanceLock` releases it.
    Acquired(InstanceLock),
    /// Another live Trove Desktop instance already owns the lockfile.
    AlreadyRunning(InstanceRecord),
}

/// RAII guard for the single-instance lockfile.
#[derive(Debug)]
pub struct InstanceLock {
    path: PathBuf,
    record: InstanceRecord,
}

impl InstanceLock {
    /// Attempt to acquire the lockfile using host OS process liveness checks.
    pub fn acquire(path: &Path, record: InstanceRecord) -> Result<LockAcquisition> {
        Self::acquire_with_liveness(path, record, is_process_alive)
    }

    /// Attempt to acquire the lockfile with an injected process-liveness check (for unit tests).
    pub fn acquire_with_liveness<F>(
        path: &Path,
        record: InstanceRecord,
        is_alive: F,
    ) -> Result<LockAcquisition>
    where
        F: Fn(u32) -> bool,
    {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create lock directory {}", parent.display()))?;
        }

        for _attempt in 0..2 {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut file) => {
                    let bytes = serde_json::to_vec_pretty(&record)?;
                    file.write_all(&bytes)?;
                    file.write_all(b"\n")?;
                    file.sync_all()?;
                    return Ok(LockAcquisition::Acquired(Self {
                        path: path.to_path_buf(),
                        record,
                    }));
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                    match read_instance_record(path) {
                        Ok(Some(existing)) if existing.pid != 0 && is_alive(existing.pid) => {
                            return Ok(LockAcquisition::AlreadyRunning(existing));
                        }
                        _ => {
                            // Stale or corrupt lockfile; remove and retry once.
                            let _ = fs::remove_file(path);
                        }
                    }
                }
                Err(err) => {
                    return Err(err).with_context(|| {
                        format!("failed to create instance lockfile at {}", path.display())
                    });
                }
            }
        }

        bail!(
            "unable to acquire instance lockfile at {} after stale cleanup",
            path.display()
        )
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn record(&self) -> &InstanceRecord {
        &self.record
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        if let Ok(Some(current)) = read_instance_record(&self.path) {
            if current.pid == self.record.pid {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

/// Read an existing lockfile record if it exists and parses cleanly.
pub fn read_instance_record(path: &Path) -> Result<Option<InstanceRecord>> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(path)
        .with_context(|| format!("failed to read lockfile {}", path.display()))?;
    match serde_json::from_str::<InstanceRecord>(&raw) {
        Ok(rec) => Ok(Some(rec)),
        Err(_) => Ok(None),
    }
}

/// Write the companion daemon PID to disk.
pub fn write_pid_file(path: &Path, pid: u32) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, format!("{pid}\n"))
        .with_context(|| format!("failed to write PID file {}", path.display()))
}

/// Read a PID from disk if present and valid.
pub fn read_pid_file(path: &Path) -> Option<u32> {
    let raw = fs::read_to_string(path).ok()?;
    raw.trim().parse::<u32>().ok()
}

/// Remove a PID file if it exists.
pub fn remove_pid_file(path: &Path) {
    let _ = fs::remove_file(path);
}

/// Best-effort cross-platform process liveness check without external crates.
pub fn is_process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    if pid == std::process::id() {
        return true;
    }

    #[cfg(target_os = "linux")]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    #[cfg(target_os = "windows")]
    {
        Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .map(|out| {
                let text = String::from_utf8_lossy(&out.stdout);
                text.contains(&pid.to_string())
            })
            .unwrap_or(false)
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        false
    }
}

/// Result of a lightweight HTTP `GET /api/health` probe over `std::net::TcpStream`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthProbe {
    pub healthy: bool,
    pub status_code: u16,
    pub endpoint: String,
    pub body: String,
}

/// Perform a zero-dependency HTTP/1.1 `GET /api/health` probe over `TcpStream`.
pub fn probe_health(host: &str, port: u16, timeout: Duration) -> Result<HealthProbe> {
    let endpoint = format!("http://{host}:{port}/api/health");
    let addr = resolve_socket_addr(host, port)?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .with_context(|| format!("failed to connect to Trove daemon at {addr}"))?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;

    let request = format!(
        "GET /api/health HTTP/1.1\r\nHost: {host}:{port}\r\nUser-Agent: trove-desktop/{}\r\nAccept: application/json\r\nConnection: close\r\n\r\n",
        env!("CARGO_PKG_VERSION")
    );
    stream.write_all(request.as_bytes())?;
    stream.flush()?;

    let mut raw = Vec::with_capacity(1024);
    let _ = stream.read_to_end(&mut raw);
    parse_http_response(&raw, endpoint)
}

fn resolve_socket_addr(host: &str, port: u16) -> Result<SocketAddr> {
    (host, port)
        .to_socket_addrs()
        .with_context(|| format!("failed to resolve {host}:{port}"))?
        .next()
        .ok_or_else(|| anyhow!("no socket address resolved for {host}:{port}"))
}

fn parse_http_response(raw: &[u8], endpoint: String) -> Result<HealthProbe> {
    let text = String::from_utf8_lossy(raw);
    let mut lines = text.lines();
    let status_line = lines
        .next()
        .ok_or_else(|| anyhow!("empty HTTP response from {endpoint}"))?;
    let mut parts = status_line.split_whitespace();
    let _proto = parts
        .next()
        .ok_or_else(|| anyhow!("malformed HTTP status line: {status_line}"))?;
    let code_str = parts
        .next()
        .ok_or_else(|| anyhow!("missing HTTP status code in: {status_line}"))?;
    let status_code: u16 = code_str
        .parse()
        .with_context(|| format!("invalid HTTP status code '{code_str}'"))?;

    let body = text
        .split_once("\r\n\r\n")
        .or_else(|| text.split_once("\n\n"))
        .map(|(_, b)| b.trim().to_string())
        .unwrap_or_default();

    Ok(HealthProbe {
        healthy: (200..300).contains(&status_code),
        status_code,
        endpoint,
        body,
    })
}

/// Represent a spawnable OS command (program + arguments).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchCommand {
    pub program: String,
    pub args: Vec<String>,
}

impl LaunchCommand {
    pub fn new(
        program: impl Into<String>,
        args: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
        }
    }

    /// Convert to a `std::process::Command`.
    pub fn to_std_command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args);
        cmd
    }

    /// Spawn detached from stdio so the launcher does not block on GUI or daemon output.
    pub fn spawn_detached(&self) -> Result<Child> {
        let mut cmd = self.to_std_command();
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd.spawn()
            .with_context(|| format!("failed to spawn '{}'", self.program))
    }
}

/// Build the companion daemon command:
/// `trove serve --bind 127.0.0.1:<port> --db <db_path>`
pub fn build_daemon_command(trove_bin: &Path, bind_addr: &str, db_path: &Path) -> LaunchCommand {
    LaunchCommand::new(
        trove_bin.to_string_lossy().into_owned(),
        [
            "serve".to_string(),
            "--bind".to_string(),
            bind_addr.to_string(),
            "--db".to_string(),
            db_path.to_string_lossy().into_owned(),
        ],
    )
}

/// Locate the companion `trove` executable next to the current binary or on `$PATH`.
pub fn locate_trove_binary(
    platform: Platform,
    current_exe: Option<&Path>,
    path_var: Option<&OsStr>,
) -> Option<PathBuf> {
    let bin_name = platform.trove_binary_name();

    if let Some(exe) = current_exe {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(bin_name);
            if sibling.is_file() {
                return Some(sibling);
            }
        }
    }

    if let Some(paths) = path_var {
        for dir in std::env::split_paths(paths) {
            let candidate = dir.join(bin_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

/// Check if an executable or application bundle exists on the current host.
pub fn host_command_exists(candidate: &str) -> bool {
    let path = Path::new(candidate);
    if path.is_absolute() || candidate.contains(std::path::MAIN_SEPARATOR) {
        return path.exists();
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            if dir.join(candidate).is_file() {
                return true;
            }
        }
    }
    false
}

/// Build a platform-native frameless desktop window launch command (`--app=<url>`),
/// falling back cleanly to the OS default browser opener when no Chromium/Edge binary is found.
pub fn build_window_command<F>(
    platform: Platform,
    url: &str,
    profile_dir: Option<&Path>,
    has_candidate: F,
) -> LaunchCommand
where
    F: Fn(&str) -> bool,
{
    match platform {
        Platform::Linux => {
            const LINUX_APPS: &[&str] = &[
                "chromium",
                "chromium-browser",
                "google-chrome",
                "brave-browser",
                "microsoft-edge",
            ];
            for browser in LINUX_APPS {
                if has_candidate(browser) {
                    let mut args = vec![
                        format!("--app={url}"),
                        "--new-window".to_string(),
                        format!("--class={APP_ID}"),
                    ];
                    if let Some(dir) = profile_dir {
                        args.push(format!("--user-data-dir={}", dir.display()));
                    }
                    return LaunchCommand::new(*browser, args);
                }
            }
            LaunchCommand::new("xdg-open", [url])
        }
        Platform::Windows => {
            const WINDOWS_APPS: &[&str] = &[
                "msedge.exe",
                r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
                r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
                "chrome.exe",
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
                "brave.exe",
            ];
            for browser in WINDOWS_APPS {
                if has_candidate(browser) {
                    let mut args = vec![format!("--app={url}"), "--new-window".to_string()];
                    if let Some(dir) = profile_dir {
                        args.push(format!("--user-data-dir={}", dir.display()));
                    }
                    return LaunchCommand::new(*browser, args);
                }
            }
            LaunchCommand::new("cmd", ["/C", "start", "", url])
        }
        Platform::MacOs => {
            const MAC_APPS: &[(&str, &str)] = &[
                ("/Applications/Google Chrome.app", "Google Chrome"),
                ("/Applications/Brave Browser.app", "Brave Browser"),
                ("/Applications/Microsoft Edge.app", "Microsoft Edge"),
                ("/Applications/Chromium.app", "Chromium"),
            ];
            for (bundle_path, app_name) in MAC_APPS {
                if has_candidate(bundle_path) {
                    let mut args = vec![
                        "-na".to_string(),
                        (*app_name).to_string(),
                        "--args".to_string(),
                        format!("--app={url}"),
                        "--new-window".to_string(),
                    ];
                    if let Some(dir) = profile_dir {
                        args.push(format!("--user-data-dir={}", dir.display()));
                    }
                    return LaunchCommand::new("open", args);
                }
            }
            LaunchCommand::new("open", [url])
        }
    }
}

/// Ensure the local SQLite memory vault exists and return its health summary via `trove-memory`.
pub fn inspect_or_init_vault(db_path: &Path) -> Result<VaultHealth> {
    if let Some(parent) = db_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let store = MemoryStore::open(db_path)
        .with_context(|| format!("failed to open Trove vault at {}", db_path.display()))?;
    store
        .health()
        .with_context(|| format!("failed to query vault health at {}", db_path.display()))
}

/// Outcome of ensuring the companion `trove` daemon is running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DaemonStartup {
    /// Connected to an already-running healthy daemon.
    AttachedExisting { health: HealthProbe },
    /// Spawned a new companion `trove serve` daemon and confirmed `/api/health` is ready.
    Spawned {
        pid: u32,
        command: LaunchCommand,
        health: HealthProbe,
    },
}

/// Ensure the local Trove daemon is reachable on `config.bind_host:config.port`,
/// launching `trove serve --bind <host>:<port> --db <db_path>` if needed.
pub fn ensure_daemon_running(
    paths: &AppPaths,
    config: &DesktopConfig,
    startup_timeout: Duration,
) -> Result<DaemonStartup> {
    let probe_timeout = Duration::from_millis(400);
    if let Ok(health) = probe_health(&config.bind_host, config.port, probe_timeout) {
        if health.healthy {
            return Ok(DaemonStartup::AttachedExisting { health });
        }
    }

    let db_path = config.effective_db_path(paths);
    let _ = inspect_or_init_vault(&db_path)?;

    let current_exe = std::env::current_exe().ok();
    let path_var = std::env::var_os("PATH");
    let trove_bin = locate_trove_binary(
        Platform::current(),
        current_exe.as_deref(),
        path_var.as_deref(),
    )
    .ok_or_else(|| {
        anyhow!(
            "could not locate companion '{}' binary next to trove-desktop or on PATH",
            Platform::current().trove_binary_name()
        )
    })?;

    let command = build_daemon_command(&trove_bin, &config.bind_addr(), &db_path);
    let child = command.spawn_detached()?;
    let pid = child.id();
    write_pid_file(&paths.pid_path, pid)?;

    let deadline = Instant::now() + startup_timeout;
    while Instant::now() < deadline {
        if let Ok(health) = probe_health(&config.bind_host, config.port, probe_timeout) {
            if health.healthy {
                return Ok(DaemonStartup::Spawned {
                    pid,
                    command,
                    health,
                });
            }
        }
        thread::sleep(Duration::from_millis(100));
    }

    bail!(
        "spawned '{}' (pid {pid}), but {} did not become healthy within {:?}",
        command.program,
        config.base_url(),
        startup_timeout
    )
}

/// Runtime status snapshot reported by `trove-desktop --status`.
#[derive(Debug, Clone, Serialize)]
pub struct RuntimeStatus {
    pub platform: Platform,
    pub paths: AppPaths,
    pub config: DesktopConfig,
    pub instance: Option<InstanceRecord>,
    pub instance_alive: bool,
    pub daemon_pid: Option<u32>,
    pub daemon_alive: bool,
    pub health: Option<HealthProbe>,
    pub vault_health: Option<VaultHealth>,
}

/// Collect current desktop, daemon, and vault status.
pub fn collect_status(paths: &AppPaths, config: &DesktopConfig) -> RuntimeStatus {
    let instance = read_instance_record(&paths.lock_path).ok().flatten();
    let instance_alive = instance
        .as_ref()
        .map(|rec| is_process_alive(rec.pid))
        .unwrap_or(false);
    let daemon_pid = read_pid_file(&paths.pid_path);
    let daemon_alive = daemon_pid.map(is_process_alive).unwrap_or(false);
    let health = probe_health(&config.bind_host, config.port, Duration::from_millis(400)).ok();
    let db_path = config.effective_db_path(paths);
    let vault_health = if db_path.exists() {
        inspect_or_init_vault(&db_path).ok()
    } else {
        None
    };

    RuntimeStatus {
        platform: Platform::current(),
        paths: paths.clone(),
        config: config.clone(),
        instance,
        instance_alive,
        daemon_pid,
        daemon_alive,
        health,
        vault_health,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_test_dir(label: &str) -> PathBuf {
        let n = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "trove-desktop-test-{}-{}-{}",
            label,
            std::process::id(),
            n
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn resolves_linux_xdg_and_fallback_paths() {
        let env_xdg = MapEnv::from_pairs([
            ("XDG_DATA_HOME", "/home/alice/.custom-data"),
            ("HOME", "/home/alice"),
        ]);
        let paths = AppPaths::resolve_for(Platform::Linux, &env_xdg).unwrap();
        assert_eq!(
            paths.data_dir,
            PathBuf::from("/home/alice/.custom-data/trove")
        );
        assert_eq!(
            paths.config_path,
            PathBuf::from("/home/alice/.custom-data/trove/desktop-config.json")
        );
        assert_eq!(
            paths.db_path,
            PathBuf::from("/home/alice/.custom-data/trove/trove.db")
        );

        let env_home = MapEnv::from_pairs([("HOME", "/home/bob")]);
        let fallback = AppPaths::resolve_for(Platform::Linux, &env_home).unwrap();
        assert_eq!(
            fallback.data_dir,
            PathBuf::from("/home/bob/.local/share/trove")
        );
    }

    #[test]
    fn resolves_windows_appdata_and_userprofile_paths() {
        let env_appdata = MapEnv::from_pairs([("APPDATA", r"C:\Users\Anish\AppData\Roaming")]);
        let paths = AppPaths::resolve_for(Platform::Windows, &env_appdata).unwrap();
        assert_eq!(
            paths.data_dir,
            PathBuf::from(r"C:\Users\Anish\AppData\Roaming\Trove")
        );

        let env_profile = MapEnv::from_pairs([("USERPROFILE", r"C:\Users\Anish")]);
        let fallback = AppPaths::resolve_for(Platform::Windows, &env_profile).unwrap();
        assert_eq!(
            fallback.data_dir,
            PathBuf::from(r"C:\Users\Anish\AppData\Roaming\Trove")
        );
    }

    #[test]
    fn resolves_macos_application_support_path() {
        let env = MapEnv::from_pairs([("HOME", "/Users/anish")]);
        let paths = AppPaths::resolve_for(Platform::MacOs, &env).unwrap();
        assert_eq!(
            paths.data_dir,
            PathBuf::from("/Users/anish/Library/Application Support/Trove")
        );
        assert_eq!(
            paths.db_path,
            PathBuf::from("/Users/anish/Library/Application Support/Trove/trove.db")
        );
    }

    #[test]
    fn generates_linux_window_commands_and_fallback() {
        let url = "http://127.0.0.1:7370/app/";
        let profile = Path::new("/tmp/trove-profile");

        let chromium =
            build_window_command(Platform::Linux, url, Some(profile), |b| b == "chromium");
        assert_eq!(chromium.program, "chromium");
        assert!(chromium.args.contains(&format!("--app={url}")));
        assert!(chromium.args.contains(&format!("--class={APP_ID}")));
        assert!(chromium
            .args
            .contains(&"--user-data-dir=/tmp/trove-profile".to_string()));

        let chrome = build_window_command(Platform::Linux, url, None, |b| b == "google-chrome");
        assert_eq!(chrome.program, "google-chrome");
        assert_eq!(chrome.args[0], format!("--app={url}"));

        let brave = build_window_command(Platform::Linux, url, None, |b| b == "brave-browser");
        assert_eq!(brave.program, "brave-browser");

        let fallback = build_window_command(Platform::Linux, url, None, |_| false);
        assert_eq!(fallback.program, "xdg-open");
        assert_eq!(fallback.args, vec![url.to_string()]);
    }

    #[test]
    fn generates_windows_window_commands_and_fallback() {
        let url = "http://127.0.0.1:7370/app/";

        let edge = build_window_command(Platform::Windows, url, None, |b| b == "msedge.exe");
        assert_eq!(edge.program, "msedge.exe");
        assert_eq!(
            edge.args,
            vec![format!("--app={url}"), "--new-window".into()]
        );

        let chrome = build_window_command(Platform::Windows, url, None, |b| b == "chrome.exe");
        assert_eq!(chrome.program, "chrome.exe");
        assert_eq!(chrome.args[0], format!("--app={url}"));

        let fallback = build_window_command(Platform::Windows, url, None, |_| false);
        assert_eq!(fallback.program, "cmd");
        assert_eq!(fallback.args, vec!["/C", "start", "", url]);
    }

    #[test]
    fn generates_macos_window_commands_and_fallback() {
        let url = "http://127.0.0.1:7370/app/";

        let chrome = build_window_command(Platform::MacOs, url, None, |b| {
            b == "/Applications/Google Chrome.app"
        });
        assert_eq!(chrome.program, "open");
        assert_eq!(
            chrome.args,
            vec![
                "-na",
                "Google Chrome",
                "--args",
                &format!("--app={url}"),
                "--new-window"
            ]
        );

        let fallback = build_window_command(Platform::MacOs, url, None, |_| false);
        assert_eq!(fallback.program, "open");
        assert_eq!(fallback.args, vec![url.to_string()]);
    }

    #[test]
    fn persists_and_reloads_desktop_config() {
        let dir = temp_test_dir("config");
        let paths = AppPaths::from_data_dir(dir.clone());

        // Missing file loads defaults cleanly.
        let initial = DesktopConfig::load(&paths.config_path).unwrap();
        assert_eq!(initial, DesktopConfig::default());
        assert_eq!(initial.port, 7370);
        assert_eq!(initial.effective_db_path(&paths), paths.db_path);

        let custom = DesktopConfig {
            bind_host: "127.0.0.1".into(),
            port: 8420,
            theme: DesktopTheme::Ink,
            auto_launch: true,
            sync_server_url: Some("https://sync.example.com".into()),
            db_path: Some(dir.join("custom.db")),
        };
        custom.save(&paths.config_path).unwrap();

        let reloaded = DesktopConfig::load(&paths.config_path).unwrap();
        assert_eq!(reloaded, custom);
        assert_eq!(reloaded.base_url(), "http://127.0.0.1:8420");
        assert_eq!(reloaded.studio_url(), "http://127.0.0.1:8420/app/");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn handles_single_instance_lock_live_and_stale_recovery() {
        let dir = temp_test_dir("lock");
        let lock_path = dir.join("trove-desktop.lock");

        let rec1 = InstanceRecord {
            pid: 4242,
            port: 7370,
            db_path: dir.join("trove.db"),
            started_at_unix: 1_700_000_000,
        };
        let lock = match InstanceLock::acquire_with_liveness(&lock_path, rec1.clone(), |_| true)
            .unwrap()
        {
            LockAcquisition::Acquired(guard) => guard,
            LockAcquisition::AlreadyRunning(_) => panic!("expected fresh lock acquisition"),
        };
        assert!(lock_path.exists());

        // While PID 4242 is alive, a second instance sees AlreadyRunning.
        let rec2 = InstanceRecord {
            pid: 9999,
            port: 7370,
            db_path: dir.join("trove.db"),
            started_at_unix: 1_700_000_010,
        };
        match InstanceLock::acquire_with_liveness(&lock_path, rec2.clone(), |pid| pid == 4242)
            .unwrap()
        {
            LockAcquisition::AlreadyRunning(existing) => assert_eq!(existing.pid, 4242),
            LockAcquisition::Acquired(_) => panic!("expected AlreadyRunning when owner is alive"),
        }

        // If owner PID is dead (stale lockfile), a new instance reclaims it cleanly.
        let reclaimed =
            match InstanceLock::acquire_with_liveness(&lock_path, rec2.clone(), |_| false).unwrap()
            {
                LockAcquisition::Acquired(guard) => guard,
                LockAcquisition::AlreadyRunning(_) => panic!("expected stale lock recovery"),
            };
        assert_eq!(reclaimed.record().pid, 9999);

        // Dropping the old lock guard must NOT delete the new owner's lockfile!
        drop(lock);
        assert!(lock_path.exists());
        assert_eq!(read_instance_record(&lock_path).unwrap().unwrap().pid, 9999);

        // Dropping the current owner releases the lockfile.
        drop(reclaimed);
        assert!(!lock_path.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn probes_http_health_over_tcp_stream() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();

        let server = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                let body = r#"{"status":"ok","memories":12}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let probe = probe_health("127.0.0.1", port, Duration::from_secs(2)).unwrap();
        assert!(probe.healthy);
        assert_eq!(probe.status_code, 200);
        assert_eq!(probe.body, r#"{"status":"ok","memories":12}"#);
        server.join().unwrap();
    }

    #[test]
    fn builds_daemon_command_and_initializes_vault() {
        let dir = temp_test_dir("vault");
        let db_path = dir.join("trove.db");
        let cmd = build_daemon_command(
            Path::new("/usr/local/bin/trove"),
            "127.0.0.1:7370",
            &db_path,
        );
        assert_eq!(cmd.program, "/usr/local/bin/trove");
        assert_eq!(
            cmd.args,
            vec![
                "serve".to_string(),
                "--bind".to_string(),
                "127.0.0.1:7370".to_string(),
                "--db".to_string(),
                db_path.to_string_lossy().into_owned(),
            ]
        );

        let health = inspect_or_init_vault(&db_path).unwrap();
        assert_eq!(health.status, "ok");
        assert!(db_path.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
