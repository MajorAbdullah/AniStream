//! Playback in a separately installed player (IINA or VLC).

use std::path::Path;
use std::process::{Child, Stdio};

use moviebox_tui::player::{self, PlayerKind};
use moviebox_tui::providers::models::PlaybackSource;

/// The external players found on this computer, as settings values.
pub fn available() -> Vec<&'static str> {
    player::detect()
        .into_iter()
        .filter(|kind| matches!(kind, PlayerKind::Iina | PlayerKind::Vlc))
        .map(|kind| kind.config_key())
        .collect()
}

/// `None` means the built-in player.
pub fn parse(value: Option<&str>) -> Option<PlayerKind> {
    value
        .and_then(PlayerKind::parse)
        .filter(|kind| matches!(kind, PlayerKind::Iina | PlayerKind::Vlc))
}

/// VLC cannot send arbitrary request headers, and neither player can be
/// given a DASH stream directly, so those go through the local proxy.
pub fn needs_proxy(kind: PlayerKind, source: &PlaybackSource) -> bool {
    player::is_dash_url(&source.url)
        || (kind == PlayerKind::Vlc
            && source.headers.iter().any(|(name, _)| {
                !name.eq_ignore_ascii_case("referer") && !name.eq_ignore_ascii_case("user-agent")
            }))
}

/// Starts the player. The stream proxy, if any, is handed back to be kept
/// alive while the video plays.
pub fn launch(
    kind: PlayerKind,
    source: &PlaybackSource,
    subtitle: Option<&Path>,
    proxy: Option<(String, Child)>,
    resume: Option<u64>,
) -> Result<Option<Child>, String> {
    let (url, proxy) = match proxy {
        Some((url, child)) => (url, Some(child)),
        None => (source.url.clone(), None),
    };
    let subtitle = subtitle.map(|path| path.to_string_lossy().into_owned());
    let mut command = player::command(
        kind,
        &url,
        subtitle.as_deref(),
        &source.headers,
        None,
        resume,
        None,
        source.max_height,
    );
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    player::configure_detached_process(&mut command);
    match command.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(proxy)
        }
        Err(err) => {
            if let Some(mut proxy) = proxy {
                let _ = proxy.kill();
                let _ = proxy.wait();
            }
            Err(format!("Could not open {}: {err}", kind.label()))
        }
    }
}
