//! Updates the Mac app by rebuilding it from its source folder, with the
//! steps in `scripts/update-mac.sh`.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde::Serialize;
use tauri::{AppHandle, Manager};

const SCRIPT: &str = include_str!("../../../scripts/update-mac.sh");

/// The updater passes this when it builds, since it builds from a temporary copy.
fn source() -> PathBuf {
    option_env!("MOVIEBOX_SOURCE_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        PathBuf::from,
    )
}

fn cache(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("update");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn script(command: &str, app: &AppHandle) -> Result<Command, String> {
    let mut bash = Command::new("/bin/bash");
    bash.args(["-c", SCRIPT, "update", command])
        .arg(source())
        .arg(cache(app)?)
        .stdin(Stdio::null());
    Ok(bash)
}

/// Runs the script on its own, so that it outlives the app it replaces.
fn detached(mut bash: Command, log: PathBuf) -> Result<u32, String> {
    let out = std::fs::File::create(log).map_err(|e| e.to_string())?;
    let errors = out.try_clone().map_err(|e| e.to_string())?;
    bash.stdout(out).stderr(errors);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut bash, 0);
    let mut child = bash.spawn().map_err(|e| e.to_string())?;
    let pid = child.id();
    // Collect it when it ends, or it would still look alive.
    std::thread::spawn(move || child.wait());
    Ok(pid)
}

fn running(cache: &std::path::Path) -> bool {
    let Ok(pid) = std::fs::read_to_string(cache.join("build.pid")) else {
        return false;
    };
    Command::new("kill")
        .args(["-0", pid.trim()])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[derive(Serialize, Default)]
pub struct Status {
    supported: bool,
    running: bool,
    /// A built update is waiting for a restart.
    ready: bool,
    step: String,
    error: String,
}

#[tauri::command]
pub fn update_status(app: AppHandle) -> Result<Status, String> {
    if !cfg!(target_os = "macos") || !source().join(".git").exists() {
        return Ok(Status::default());
    }
    let cache = cache(&app)?;
    let log = std::fs::read(cache.join("build.log")).unwrap_or_default();
    let log = String::from_utf8_lossy(&log);
    let last = |prefix: &str| {
        log.lines()
            .rev()
            .find_map(|line| line.strip_prefix(prefix))
            .unwrap_or_default()
            .to_string()
    };
    let running = running(&cache);
    let ready = !running && cache.join("staged/AniStream.app").is_dir();
    let step = last("STEP ");
    let mut error = last("FAILED ");
    if error.is_empty() && !running && !ready && !step.is_empty() && step != "Ready" {
        error = "The update stopped before it finished.".to_string();
    }
    Ok(Status {
        supported: true,
        running,
        ready,
        step,
        error,
    })
}

#[derive(Serialize, Default)]
pub struct Found {
    version: String,
    new_version: Option<String>,
    changes: Vec<String>,
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Found, String> {
    let mut bash = script("check", &app)?;
    let out = tauri::async_runtime::spawn_blocking(move || bash.output())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let mut found = Found::default();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        match line.split_once(' ') {
            Some(("VERSION", value)) => found.version = value.to_string(),
            Some(("NEWVERSION", value)) => found.new_version = Some(value.to_string()),
            Some(("CHANGE", value)) => found.changes.push(value.to_string()),
            Some(("FAILED", value)) => return Err(value.to_string()),
            _ => {}
        }
    }
    if !out.status.success() || found.version.is_empty() {
        return Err("Could not check for updates.".to_string());
    }
    Ok(found)
}

#[tauri::command]
pub fn update_build(app: AppHandle) -> Result<(), String> {
    let cache = cache(&app)?;
    if running(&cache) {
        return Ok(());
    }
    let pid = detached(script("build", &app)?, cache.join("build.log"))?;
    std::fs::write(cache.join("build.pid"), pid.to_string()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_install(app: AppHandle) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // AniStream.app/Contents/MacOS/anistream
    let bundle = exe
        .ancestors()
        .nth(3)
        .filter(|path| path.extension().is_some_and(|e| e == "app"))
        .ok_or("Only an installed app can update itself.")?;
    let mut bash = script("install", &app)?;
    bash.arg(bundle).arg(std::process::id().to_string());
    detached(bash, cache(&app)?.join("install.log")).map(|_| ())
}
