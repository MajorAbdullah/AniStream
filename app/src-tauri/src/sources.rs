//! Checks what a source's links really hold.
//!
//! MovieBox makes its quality labels up: one stream is listed as 1080p, 720p
//! and 480p whatever it contains, and a file called 480p can be the sharper one.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use moviebox_tui::player::is_dash_url;
use moviebox_tui::providers::models::{PlaybackSource, ProviderKind, Release};

const TIMEOUT: Duration = Duration::from_secs(12);
const CHANNEL_TIMEOUT: Duration = Duration::from_secs(10);
/// Some channel servers turn mpv's own name away.
pub const BROWSER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36";
const CHANNELS_AT_ONCE: usize = 48;
/// A film shorter than this is a cut-down copy, and the label says so.
const SHORT_MOVIE_SECS: f64 = 20.0 * 60.0;

#[derive(Clone)]
struct Found {
    /// Quality class and, when the file holds several, its estimated size.
    videos: Vec<(u64, Option<u64>)>,
    seconds: f64,
}

/// Keyed by the address without its signature.
static SEEN: LazyLock<Mutex<HashMap<String, Found>>> = LazyLock::new(Mutex::default);

/// The usual name for a picture size. Widescreen films are cropped, so the
/// width counts as much as the height: 1280x536 is 720p.
pub fn class(width: u64, height: u64) -> u64 {
    let by_width = match width {
        3000.. => 2160,
        2300.. => 1440,
        1800.. => 1080,
        1200.. => 720,
        _ => 0,
    };
    let by_height = match height {
        2000.. => 2160,
        1300.. => 1440,
        1000.. => 1080,
        700.. => 720,
        560.. => 576,
        440.. => 480,
        _ => 360,
    };
    by_width.max(by_height)
}

fn client() -> Option<reqwest::Client> {
    moviebox_tui::net::http_client_builder_base()
        .timeout(TIMEOUT)
        .build()
        .ok()
}

fn with_headers(
    mut request: reqwest::RequestBuilder,
    headers: &[(String, String)],
) -> reqwest::RequestBuilder {
    for (name, value) in headers {
        request = request.header(name, value);
    }
    request
}

pub enum Reach {
    Ok,
    /// The server is refusing requests from this computer for now.
    Busy,
    Gone,
}

/// Asks for what a player asks for. Some servers hand out the first byte and
/// then refuse the rest, so a file is tried from further in.
pub async fn reach(source: &PlaybackSource) -> Reach {
    let Some(client) = client() else {
        return Reach::Ok;
    };
    let range = if is_dash_url(&source.url) {
        "bytes=0-"
    } else {
        "bytes=1000000-"
    };
    let request = client.get(&source.url).header("Range", range);
    match with_headers(request, &source.headers).send().await {
        Ok(response) if response.status().is_success() => Reach::Ok,
        Ok(response) if response.status().as_u16() == 429 => Reach::Busy,
        _ => Reach::Gone,
    }
}

#[derive(serde::Deserialize)]
pub struct Link {
    url: String,
    headers: Vec<(String, String)>,
}

/// Whether one request gets something a player could open. Anything unclear
/// counts as answering, so that a working channel is not hidden.
async fn answers(client: &reqwest::Client, link: &Link, agent: Option<&str>) -> bool {
    let mut request = with_headers(client.get(&link.url), &link.headers);
    if let Some(agent) = agent {
        request = request.header("User-Agent", agent);
    }
    let mut response = match request.send().await {
        Ok(response) => response,
        // mpv does not check certificates, so a bad one still plays.
        Err(error) => {
            return format!("{error:?}")
                .to_ascii_lowercase()
                .contains("certificate");
        }
    };
    // "Too many requests" says nothing about the channel.
    if response.status().as_u16() == 429 {
        return true;
    }
    if !response.status().is_success() {
        return false;
    }
    let kind = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if key(&link.url).ends_with(".m3u8") {
        // Error pages often come back as "200 OK".
        return matches!(response.chunk().await, Ok(Some(first))
            if String::from_utf8_lossy(&first).trim_start_matches('\u{feff}').trim_start().starts_with("#EXT"));
    }
    !kind.starts_with("text/html")
}

async fn is_dead(client: &reqwest::Client, link: Link) -> Option<String> {
    if !moviebox_tui::net::is_http_url(&link.url) {
        return None;
    }
    let own_agent = link
        .headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("user-agent"));
    // The same two tries the player makes.
    let first = (!own_agent).then_some("libmpv");
    if answers(client, &link, first).await
        || (!own_agent && answers(client, &link, Some(BROWSER_AGENT)).await)
    {
        return None;
    }
    Some(link.url)
}

/// The addresses among `links` that no server answers for.
pub async fn dead_links(links: Vec<Link>) -> Vec<String> {
    use futures::StreamExt;
    let Ok(client) = moviebox_tui::net::http_client_builder_base()
        .timeout(CHANNEL_TIMEOUT)
        .build()
    else {
        return Vec::new();
    };
    futures::stream::iter(links)
        .map(|link| is_dead(&client, link))
        .buffer_unordered(CHANNELS_AT_ONCE)
        .filter_map(std::future::ready)
        .collect()
        .await
}

async fn inspect_manifest(url: &str, headers: &[(String, String)]) -> Option<Found> {
    let response = with_headers(client()?.get(url), headers)
        .send()
        .await
        .ok()?;
    let text = response.error_for_status().ok()?.text().await.ok()?;
    let info = crate::dash::info(&text)?;
    let mut videos: Vec<(u64, Option<u64>)> = Vec::new();
    let mut pictures = info.pictures;
    pictures.sort_by_key(|p| std::cmp::Reverse(p.bandwidth));
    for picture in pictures {
        let class = class(picture.width, picture.height);
        if !videos.iter().any(|(seen, _)| *seen == class) {
            let bits = (picture.bandwidth + info.audio_bandwidth) as f64 * info.seconds;
            videos.push((class, Some((bits / 8.0) as u64).filter(|&b| b > 0)));
        }
    }
    (!videos.is_empty()).then_some(Found {
        videos,
        seconds: info.seconds,
    })
}

/// ffprobe comes with ffmpeg, and the Windows installer carries it. Without it
/// the label stays.
fn inspect_file(url: &str, headers: &[(String, String)]) -> Option<Found> {
    let headers: String = headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}\r\n"))
        .collect();
    let mut command = std::process::Command::new("ffprobe");
    // Without this Windows flashes a console window for every file.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(
        &mut command,
        moviebox_tui::player::CREATE_NO_WINDOW,
    );
    command.args(["-v", "error", "-rw_timeout", "8000000"]);
    if !headers.is_empty() {
        command.args(["-headers", &headers]);
    }
    command.args(["-select_streams", "v:0", "-show_entries"]);
    command.args(["stream=width,height:format=duration", "-of", "json", url]);
    let out = command.output().ok()?;
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let stream = json.get("streams")?.get(0)?;
    let class = class(
        stream.get("width")?.as_u64()?,
        stream.get("height")?.as_u64()?,
    );
    let seconds = json
        .pointer("/format/duration")
        .and_then(|v| v.as_str())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    Some(Found {
        videos: vec![(class, None)],
        seconds,
    })
}

fn key(url: &str) -> String {
    url.split('?').next().unwrap_or(url).to_string()
}

fn address(release: &Release) -> Option<(&str, &[(String, String)])> {
    let mirror = release.mirrors.first()?;
    (release.provider == ProviderKind::MovieBox)
        .then_some((mirror.resolver_url.as_str(), mirror.headers.as_slice()))
}

async fn inspect(url: String, headers: Vec<(String, String)>) {
    let found = if is_dash_url(&url) {
        inspect_manifest(&url, &headers).await
    } else {
        let url = url.clone();
        let probe = tokio::task::spawn_blocking(move || inspect_file(&url, &headers));
        tokio::time::timeout(TIMEOUT, probe)
            .await
            .ok()
            .and_then(Result::ok)
            .flatten()
    };
    if let Some(found) = found {
        SEEN.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key(&url), found);
    }
}

/// Relabels MovieBox releases with what their files contain, one entry per
/// real picture size. A link that cannot be read keeps its label.
pub async fn describe(releases: Vec<Release>, is_series: bool) -> Vec<Release> {
    let mut unread: HashMap<String, (String, Vec<(String, String)>)> = HashMap::new();
    {
        let seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        for (url, headers) in releases.iter().filter_map(address) {
            if !seen.contains_key(&key(url)) && unread.len() < 16 {
                unread.insert(key(url), (url.to_string(), headers.to_vec()));
            }
        }
    }
    futures::future::join_all(unread.into_values().map(|(u, h)| inspect(u, h))).await;
    let seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner).clone();
    relabel(releases, is_series, &seen)
}

fn relabel(releases: Vec<Release>, is_series: bool, seen: &HashMap<String, Found>) -> Vec<Release> {
    let mut done = std::collections::HashSet::new();
    let mut out = Vec::new();
    for release in releases {
        let Some((key, found)) = address(&release)
            .map(|(url, _)| key(url))
            .and_then(|key| seen.get(&key).map(|found| (key, found)))
        else {
            out.push(release);
            continue;
        };
        // The same file listed again under another made-up size.
        if !done.insert(key) {
            continue;
        }
        for &(class, size) in &found.videos {
            let mut copy = release.clone();
            let quality = format!("{class}p");
            if let Some(old) = copy.quality.as_deref() {
                copy.filename = copy.filename.replace(old, &quality);
                for mirror in &mut copy.mirrors {
                    mirror.label = mirror.label.replace(old, &quality);
                }
            }
            copy.quality = Some(quality);
            if found.videos.len() > 1 {
                copy.size_bytes = size.or(copy.size_bytes);
            }
            if !is_series && found.seconds > 0.0 && found.seconds < SHORT_MOVIE_SECS {
                copy.filename = format!(
                    "only {} min · {}",
                    (found.seconds / 60.0).round() as u64,
                    copy.filename
                );
            }
            out.push(copy);
        }
    }
    // Cut-down copies go last, then the sharpest first, then the biggest.
    out.sort_by_key(|r| {
        (
            r.filename.starts_with("only "),
            std::cmp::Reverse(r.resolution_u64()),
            std::cmp::Reverse(r.size_bytes),
        )
    });
    out
}

#[cfg(test)]
mod tests {
    use super::class;

    #[test]
    fn cropped_pictures_keep_their_class() {
        assert_eq!(class(1280, 536), 720);
        assert_eq!(class(1152, 480), 480);
        assert_eq!(class(1746, 720), 720);
        assert_eq!(class(1920, 800), 1080);
        assert_eq!(class(1024, 576), 576);
        assert_eq!(class(640, 360), 360);
    }
}
