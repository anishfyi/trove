//! Native desktop launcher CLI for Trove (`trove-desktop`).

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use serde::Serialize;
use trove_desktop::{
    build_window_command, collect_status, ensure_daemon_running, host_command_exists, AppPaths,
    DaemonStartup, DesktopConfig, DesktopTheme, InstanceLock, InstanceRecord, LockAcquisition,
    Platform,
};

#[derive(Debug, Parser)]
#[command(
    name = "trove-desktop",
    version,
    about = "Native desktop app launcher & daemon manager for Trove HQ Studio"
)]
struct Cli {
    /// Start or attach to the local daemon without opening a desktop window.
    #[arg(long)]
    headless: bool,

    /// Print resolved platform paths and effective desktop configuration as JSON, then exit.
    #[arg(long)]
    print_config: bool,

    /// Probe local daemon health, single-instance lock, and SQLite vault status, then exit.
    #[arg(long)]
    status: bool,

    /// Override the loopback bind port (defaults to desktop-config.json or 7370).
    #[arg(long)]
    port: Option<u16>,

    /// Override the SQLite memory database path.
    #[arg(long)]
    db: Option<PathBuf>,

    /// Override the bind host address (default: 127.0.0.1).
    #[arg(long)]
    bind: Option<String>,

    /// Set UI theme preference (system, paper, ink).
    #[arg(long)]
    theme: Option<DesktopTheme>,

    /// Set optional remote sync server URL.
    #[arg(long)]
    sync_url: Option<String>,

    /// Configure whether Trove should auto-launch on desktop login.
    #[arg(long)]
    auto_launch: Option<bool>,

    /// Persist any CLI overrides to desktop-config.json.
    #[arg(long)]
    save_config: bool,

    /// Override the Studio URL opened in the native app window.
    #[arg(long)]
    url: Option<String>,

    /// Emit machine-readable JSON output for --status.
    #[arg(long)]
    json: bool,
}

#[derive(Serialize)]
struct ConfigDump<'a> {
    platform: Platform,
    paths: &'a AppPaths,
    config: &'a DesktopConfig,
    effective_db_path: PathBuf,
    studio_url: String,
    window_command: trove_desktop::LaunchCommand,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let paths = AppPaths::resolve()?;
    paths.ensure_dirs()?;

    let mut config = DesktopConfig::load(&paths.config_path)?;
    if let Some(port) = cli.port {
        config.port = port;
    }
    if let Some(bind) = cli.bind {
        config.bind_host = bind;
    }
    if let Some(db) = cli.db {
        config.db_path = Some(db);
    }
    if let Some(theme) = cli.theme {
        config.theme = theme;
    }
    if let Some(sync_url) = cli.sync_url {
        config.sync_server_url = if sync_url.trim().is_empty() {
            None
        } else {
            Some(sync_url)
        };
    }
    if let Some(auto_launch) = cli.auto_launch {
        config.auto_launch = auto_launch;
    }

    if cli.save_config || !paths.config_path.exists() {
        config.save(&paths.config_path)?;
    }

    let studio_url = cli.url.unwrap_or_else(|| config.studio_url());
    let platform = Platform::current();

    if cli.print_config {
        let dump = ConfigDump {
            platform,
            paths: &paths,
            config: &config,
            effective_db_path: config.effective_db_path(&paths),
            studio_url: studio_url.clone(),
            window_command: build_window_command(
                platform,
                &studio_url,
                Some(&paths.browser_profile_dir),
                host_command_exists,
            ),
        };
        println!("{}", serde_json::to_string_pretty(&dump)?);
        return Ok(());
    }

    if cli.status {
        let status = collect_status(&paths, &config);
        if cli.json {
            println!("{}", serde_json::to_string_pretty(&status)?);
        } else {
            println!("Trove Desktop Status ({:?})", status.platform);
            println!("  Data dir:    {}", status.paths.data_dir.display());
            println!(
                "  Database:    {}",
                status.config.effective_db_path(&status.paths).display()
            );
            println!("  Endpoint:    {}", status.config.base_url());
            println!(
                "  Lockfile:    {}",
                match (&status.instance, status.instance_alive) {
                    (Some(rec), true) => format!("active (pid {})", rec.pid),
                    (Some(rec), false) => format!("stale (pid {})", rec.pid),
                    (None, _) => "none".to_string(),
                }
            );
            println!(
                "  Daemon PID:  {}",
                match (status.daemon_pid, status.daemon_alive) {
                    (Some(pid), true) => format!("{pid} (running)"),
                    (Some(pid), false) => format!("{pid} (not running)"),
                    (None, _) => "unknown".to_string(),
                }
            );
            println!(
                "  HTTP Health: {}",
                match &status.health {
                    Some(h) if h.healthy => format!("healthy ({} {})", h.status_code, h.endpoint),
                    Some(h) => format!("unhealthy ({} {})", h.status_code, h.endpoint),
                    None => "unreachable".to_string(),
                }
            );
            if let Some(vh) = &status.vault_health {
                println!(
                    "  Vault:       {} (memories={}, docs={}, edges={}, namespaces={})",
                    vh.status,
                    vh.counts.memories,
                    vh.counts.documents,
                    vh.counts.edges,
                    vh.counts.namespaces
                );
            }
        }
        return Ok(());
    }

    let db_path = config.effective_db_path(&paths);
    let record = InstanceRecord::current(config.port, db_path);
    let _lock_guard = match InstanceLock::acquire(&paths.lock_path, record)? {
        LockAcquisition::Acquired(guard) => Some(guard),
        LockAcquisition::AlreadyRunning(existing) => {
            eprintln!(
                "Trove Desktop is already running (pid {}, port {}). Re-using active instance.",
                existing.pid, existing.port
            );
            None
        }
    };

    match ensure_daemon_running(&paths, &config, Duration::from_secs(10))? {
        DaemonStartup::AttachedExisting { health } => {
            eprintln!("Connected to existing Trove daemon at {}", health.endpoint);
        }
        DaemonStartup::Spawned { pid, health, .. } => {
            eprintln!(
                "Started Trove daemon (pid {pid}) — healthy at {}",
                health.endpoint
            );
        }
    }

    if cli.headless {
        println!(
            "Trove daemon ready at {} (headless mode; Studio at {})",
            config.base_url(),
            studio_url
        );
        return Ok(());
    }

    let window_cmd = build_window_command(
        platform,
        &studio_url,
        Some(&paths.browser_profile_dir),
        host_command_exists,
    );
    let child = window_cmd.spawn_detached()?;
    println!(
        "Launched Trove Studio ({}) via '{}' (pid {})",
        studio_url,
        window_cmd.program,
        child.id()
    );
    Ok(())
}
