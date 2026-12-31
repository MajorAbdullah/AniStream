//! Turns a DASH manifest into an mpv edit list.
//!
//! Homebrew's ffmpeg is built without DASH support, so mpv would hand such a
//! stream to yt-dlp, which leaves out the segment lengths. The total time then
//! grows as the video loads and the seek bar jumps. An edit list that states
//! every segment's length gives mpv the whole timeline from the start.

use std::collections::HashMap;
use std::fmt::Write;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use url::Url;

#[derive(Default, Clone)]
struct Template {
    init: String,
    media: String,
    timescale: f64,
    start_number: u64,
    /// Segment durations in timescale units, in playback order.
    durations: Vec<u64>,
    /// Or one length for every segment, with no list.
    every: u64,
}

#[derive(Default)]
struct Representation {
    id: String,
    bandwidth: u64,
    width: u64,
    height: u64,
    template: Template,
}

#[derive(Default)]
struct Set {
    lang: Option<String>,
    template: Template,
    representations: Vec<Representation>,
}

fn attributes(element: &BytesStart) -> HashMap<String, String> {
    element
        .attributes()
        .flatten()
        .map(|attribute| {
            let key = attribute.key.local_name().as_ref().to_string();
            let value = attribute.value.replace("&amp;", "&");
            (key, value)
        })
        .collect()
}

/// `PT2H4M52.3S` in seconds.
fn seconds(value: &str) -> Option<f64> {
    let mut total = 0.0;
    let mut number = String::new();
    let mut in_time = false;
    for c in value.strip_prefix('P')?.chars() {
        match c {
            'T' => in_time = true,
            '0'..='9' | '.' => number.push(c),
            unit => {
                let scale = match (unit, in_time) {
                    ('D', false) => 86400.0,
                    ('H', true) => 3600.0,
                    ('M', true) => 60.0,
                    ('S', true) => 1.0,
                    _ => return None,
                };
                total += number.parse::<f64>().ok()? * scale;
                number.clear();
            }
        }
    }
    Some(total)
}

/// The adaptation sets and the length of the whole presentation.
fn parse(manifest: &str) -> Option<(Vec<Set>, f64)> {
    let mut reader = Reader::from_str(manifest);
    let mut sets: Vec<Set> = Vec::new();
    let mut in_representation = false;
    let mut periods = 0;
    let mut total = 0.0;
    loop {
        match reader.read_event().ok()? {
            Event::Start(element) | Event::Empty(element) => {
                let mut found = attributes(&element);
                match element.local_name().as_ref() {
                    // A live broadcast has no fixed list of segments.
                    "MPD" if found.get("type").is_some_and(|t| t == "dynamic") => return None,
                    "MPD" => {
                        if let Some(value) = found.get("mediaPresentationDuration") {
                            total = seconds(value)?;
                        }
                    }
                    "Period" => periods += 1,
                    "AdaptationSet" => {
                        in_representation = false;
                        sets.push(Set {
                            lang: found.remove("lang"),
                            ..Set::default()
                        });
                    }
                    "Representation" => {
                        in_representation = true;
                        let set = sets.last_mut()?;
                        set.representations.push(Representation {
                            id: found.remove("id")?,
                            bandwidth: found
                                .get("bandwidth")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(0),
                            width: found.get("width").and_then(|v| v.parse().ok()).unwrap_or(0),
                            height: found
                                .get("height")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(0),
                            template: set.template.clone(),
                        });
                    }
                    name @ ("SegmentTemplate" | "S") => {
                        let set = sets.last_mut()?;
                        let template = match set.representations.last_mut() {
                            Some(representation) if in_representation => {
                                &mut representation.template
                            }
                            _ => &mut set.template,
                        };
                        if name == "S" {
                            // A negative repeat count means "until the end", which needs
                            // more than this reader knows.
                            let repeat: u64 = match found.get("r") {
                                Some(value) => value.parse().ok()?,
                                None => 0,
                            };
                            let duration: u64 = found.get("d")?.parse().ok()?;
                            if repeat > 100_000 {
                                return None;
                            }
                            template
                                .durations
                                .extend(std::iter::repeat_n(duration, repeat as usize + 1));
                        } else {
                            template.init = found.remove("initialization")?;
                            template.media = found.remove("media")?;
                            template.timescale = found
                                .get("timescale")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(1.0);
                            template.every = found
                                .get("duration")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(0);
                            template.start_number = found
                                .get("startNumber")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(1);
                        }
                    }
                    _ => {}
                }
            }
            Event::End(element) if element.local_name().as_ref() == "Representation" => {
                in_representation = false;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    (periods == 1 && !sets.is_empty()).then_some((sets, total))
}

pub struct Picture {
    pub width: u64,
    pub height: u64,
    pub bandwidth: u64,
}

pub struct Info {
    pub pictures: Vec<Picture>,
    pub audio_bandwidth: u64,
    pub seconds: f64,
}

/// The picture sizes a manifest offers and how long it runs.
pub fn info(manifest: &str) -> Option<Info> {
    let (sets, total) = parse(manifest)?;
    let (video, audio): (Vec<_>, Vec<_>) = sets
        .iter()
        .flat_map(|set| &set.representations)
        .partition(|r| r.height > 0);
    Some(Info {
        pictures: video
            .iter()
            .map(|r| Picture {
                width: r.width,
                height: r.height,
                bandwidth: r.bandwidth,
            })
            .collect(),
        audio_bandwidth: audio.iter().map(|r| r.bandwidth).max().unwrap_or(0),
        seconds: total,
    })
}

/// Fills `$Number%05d$` and its relatives.
fn fill(pattern: &str, id: &str, number: u64, time: u64) -> Option<String> {
    let mut out = String::new();
    for (index, part) in pattern.split('$').enumerate() {
        if index % 2 == 0 {
            out.push_str(part);
            continue;
        }
        let (name, format) = part.split_once('%').unwrap_or((part, ""));
        let width: usize = match format.strip_suffix('d') {
            Some(digits) => digits.parse().ok()?,
            None => 0,
        };
        match name {
            "RepresentationID" => out.push_str(id),
            "Number" => write!(out, "{number:0width$}").ok()?,
            "Time" => write!(out, "{time:0width$}").ok()?,
            "" => out.push('$'),
            _ => return None,
        }
    }
    Some(out)
}

/// mpv's length-prefixed form, which lets a URL hold any character.
fn quoted(base: &Url, path: &str) -> Option<String> {
    let url = base.join(path).ok()?.to_string();
    Some(format!("%{}%{url}", url.len()))
}

/// Returns an `edl://` address, or `None` for a manifest laid out in a way
/// this does not read, in which case the caller plays the manifest as before.
pub fn edit_list(manifest: &str, manifest_url: &str) -> Option<String> {
    let base = Url::parse(manifest_url).ok()?;
    let mut parts: Vec<String> = Vec::new();
    let (sets, total) = parse(manifest)?;
    for set in sets {
        // One stream per set: the best picture, and one per audio language.
        let Some(best) = set.representations.iter().max_by_key(|r| r.bandwidth) else {
            continue;
        };
        let template = &best.template;
        if template.timescale <= 0.0 {
            return None;
        }
        let mut durations = template.durations.clone();
        if durations.is_empty() {
            let length = template.every as f64 / template.timescale;
            let count = (total / length - 0.001).ceil();
            if template.every == 0 || !(1.0..=100_000.0).contains(&count) {
                return None;
            }
            durations = vec![template.every; count as usize];
            let last = total - length * (count - 1.0);
            *durations.last_mut()? = (last * template.timescale).round() as u64;
        }
        if !parts.is_empty() {
            parts.push("!new_stream".into());
        }
        parts.push("!no_chapters".into());
        let init = fill(&template.init, &best.id, 0, 0)?;
        parts.push(format!("!mp4_dash,init={}", quoted(&base, &init)?));
        if let Some(lang) = set.lang.as_deref()
            && lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            parts.push(format!("!track_meta,lang={lang}"));
        }
        let mut time = 0;
        for (number, duration) in (template.start_number..).zip(&durations) {
            let media = fill(&template.media, &best.id, number, time)?;
            let seconds = *duration as f64 / template.timescale;
            parts.push(format!("{},length={seconds:.6}", quoted(&base, &media)?));
            time += duration;
        }
    }
    (!parts.is_empty()).then(|| format!("edl://{}", parts.join(";")))
}

#[cfg(test)]
mod tests {
    use super::edit_list;

    const MANIFEST: &str = r#"<MPD><Period>
      <AdaptationSet contentType="video">
        <Representation id="0" bandwidth="500">
          <SegmentTemplate timescale="10" initialization="init$RepresentationID$.m4s" media="c$RepresentationID$-$Number%03d$.m4s">
            <SegmentTimeline><S t="0" d="60" r="1"/><S d="45"/></SegmentTimeline>
          </SegmentTemplate>
        </Representation>
      </AdaptationSet>
    </Period></MPD>"#;

    #[test]
    fn lists_every_segment_with_its_length() {
        let list = edit_list(MANIFEST, "http://127.0.0.1:9/a/index.mpd").unwrap();
        assert!(list.contains("!mp4_dash,init=%30%http://127.0.0.1:9/a/init0.m4s"));
        assert!(list.contains("/a/c0-001.m4s,length=6.000000"));
        assert!(list.contains("/a/c0-002.m4s,length=6.000000"));
        assert!(list.contains("/a/c0-003.m4s,length=4.500000"));
    }

    #[test]
    fn counts_segments_from_the_total_length() {
        let manifest = r#"<MPD type="static" mediaPresentationDuration="PT1M1.5S"><Period>
          <AdaptationSet><Representation id="0" bandwidth="5">
            <SegmentTemplate timescale="1000" duration="30000" initialization="i.m4s" media="c-$Number$.m4s"/>
          </Representation></AdaptationSet></Period></MPD>"#;
        let list = edit_list(manifest, "http://127.0.0.1/a.mpd").unwrap();
        assert!(list.contains("c-2.m4s,length=30.000000"));
        assert!(list.ends_with("c-3.m4s,length=1.500000"));
        assert!(
            edit_list(
                &manifest.replace("static", "dynamic"),
                "http://127.0.0.1/a.mpd"
            )
            .is_none()
        );
    }

    #[test]
    fn leaves_other_layouts_alone() {
        assert!(edit_list("<MPD><Period/></MPD>", "http://127.0.0.1/a.mpd").is_none());
    }
}
