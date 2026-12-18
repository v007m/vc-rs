//! An `image` or `audio` scorer's `of` as a scorer plugin is sent it (D1402): a data URL or bare
//! base64 as `{kind, mediaType, data}`, an http(s) URL as `{kind, url}`, which the plugin
//! fetches under its own `hosts` grant; vc never fetches it. Bare base64 is named by its first
//! bytes, and data of the other kind (an image for an `audio` scorer, say) is refused.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use vc_model::PluginScorerOf;

/// The media type of data whose first bytes match no signature.
const UNKNOWN: &str = "application/octet-stream";

/// How many leading bytes a signature may read.
const SNIFFED: usize = 16;

/// Bytes at an offset that name a media type.
struct Signature {
    /// Where they start.
    at: usize,
    /// The bytes.
    bytes: &'static [u8],
    /// Bytes that must also be at an offset, as `WEBP` after `RIFF`.
    also: Option<(usize, &'static [u8])>,
    /// The media type they name.
    media: &'static str,
}

const fn sign(at: usize, bytes: &'static [u8], media: &'static str) -> Signature {
    Signature { at, bytes, also: None, media }
}

/// The signatures, in the order they are tried.
const SIGNATURES: [Signature; 11] = [
    sign(0, b"\x89PNG\r\n\x1a\n", "image/png"),
    sign(0, b"\xff\xd8\xff", "image/jpeg"),
    sign(0, b"GIF8", "image/gif"),
    Signature { at: 0, bytes: b"RIFF", also: Some((8, b"WEBP")), media: "image/webp" },
    Signature { at: 0, bytes: b"RIFF", also: Some((8, b"WAVE")), media: "audio/wav" },
    sign(0, b"ID3", "audio/mpeg"),
    sign(0, b"\xff\xfb", "audio/mpeg"),
    sign(0, b"fLaC", "audio/flac"),
    sign(0, b"OggS", "audio/ogg"),
    Signature { at: 4, bytes: b"ftyp", also: Some((8, b"M4A ")), media: "audio/mp4" },
    sign(4, b"ftyp", "video/mp4"),
];

/// The media kinds a scorer may score, each with the family of media types that are its own and
/// how a message names it.
const FAMILIES: [(PluginScorerOf, &str, &str); 2] =
    [(PluginScorerOf::Image, "image/", "an image"), (PluginScorerOf::Audio, "audio/", "audio")];

/// `of`, rendered, as an `image` or `audio` scorer's plugin is sent it.
///
/// # Errors
///
/// Why it is no media of `kind`: not text, not a data URL, URL or base64, or data whose media
/// type is the other kind's.
pub fn sent(kind: PluginScorerOf, of: &Value) -> Result<Value, String> {
    let word = kind.word();
    let wrong = || format!("`of` is not {}: give a data URL, an http(s) URL or base64", noun(kind));
    let text = of.as_str().ok_or_else(wrong)?;
    if text.starts_with("https://") || text.starts_with("http://") {
        return Ok(json!({"kind": word, "url": text}));
    }
    let (media, data) = match text.strip_prefix("data:") {
        Some(url) => data_url(url).ok_or_else(wrong)?,
        None => (sniffed(&STANDARD.decode(text).map_err(|_| wrong())?).to_owned(), text),
    };
    if let Some((other, _, _)) = FAMILIES.iter().find(|(other, family, _)| *other != kind && media.starts_with(family))
    {
        return Err(format!("`of` is {} (`{media}`), not {}", noun(*other), noun(kind)));
    }
    Ok(json!({"kind": word, "mediaType": media, "data": data}))
}

/// A data URL's media type and base64 data, when it is a base64 one whose data decodes.
fn data_url(url: &str) -> Option<(String, &str)> {
    let (head, data) = url.split_once(',')?;
    let media = head.strip_suffix(";base64")?;
    STANDARD.decode(data).ok()?;
    Some((if media.is_empty() { UNKNOWN.to_owned() } else { media.to_owned() }, data))
}

/// The media type `bytes` start like.
fn sniffed(bytes: &[u8]) -> &'static str {
    let head = &bytes[..bytes.len().min(SNIFFED)];
    let has = |at: usize, wanted: &[u8]| head.get(at..at + wanted.len()) == Some(wanted);
    let matches = |sign: &&Signature| has(sign.at, sign.bytes) && sign.also.is_none_or(|(at, also)| has(at, also));
    SIGNATURES.iter().find(matches).map_or(UNKNOWN, |sign| sign.media)
}

/// A media kind as a message names it.
fn noun(kind: PluginScorerOf) -> &'static str {
    FAMILIES.iter().find(|(own, _, _)| *own == kind).map_or("media", |(_, _, noun)| noun)
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
