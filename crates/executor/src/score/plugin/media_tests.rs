use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use vc_model::PluginScorerOf::{Audio, Image};

use super::{sent, sniffed};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

#[test]
fn a_data_url_is_sent_with_its_media_type_and_data_as_written() {
    let data = STANDARD.encode(PNG);
    let of = json!(format!("data:image/png;base64,{data}"));
    assert_eq!(sent(Image, &of), Ok(json!({"kind": "image", "mediaType": "image/png", "data": data})));
    let untyped = json!(format!("data:;base64,{data}"));
    assert_eq!(sent(Image, &untyped).unwrap()["mediaType"], "application/octet-stream");
}

#[test]
fn a_url_is_sent_for_the_plugin_to_fetch() {
    let url = "https://cdn.example.com/a.png";
    assert_eq!(sent(Image, &json!(url)), Ok(json!({"kind": "image", "url": url})));
    assert_eq!(sent(Audio, &json!("http://x/a.wav")), Ok(json!({"kind": "audio", "url": "http://x/a.wav"})));
}

#[test]
fn bare_base64_is_named_by_its_first_bytes() {
    let of = |bytes: &[u8]| json!(STANDARD.encode(bytes));
    assert_eq!(sent(Image, &of(PNG)).unwrap()["mediaType"], "image/png");
    assert_eq!(sent(Audio, &of(b"ID3\x04\0\0\0\0")).unwrap()["mediaType"], "audio/mpeg");
    assert_eq!(sent(Audio, &of(b"\0\0\0\x20ftypM4A \0\0")).unwrap()["mediaType"], "audio/mp4");
    assert_eq!(sent(Audio, &of(b"plain bytes")).unwrap()["mediaType"], "application/octet-stream");
}

#[test]
fn every_signature_names_its_type() {
    let cases: [(&[u8], &str); 10] = [
        (PNG, "image/png"),
        (b"\xff\xd8\xff\xe0", "image/jpeg"),
        (b"GIF89a", "image/gif"),
        (b"RIFF\0\0\0\0WEBPVP8 ", "image/webp"),
        (b"RIFF\0\0\0\0WAVEfmt ", "audio/wav"),
        (b"\xff\xfb\x90\x00", "audio/mpeg"),
        (b"fLaC\0\0\0\x22", "audio/flac"),
        (b"OggS\0\x02", "audio/ogg"),
        (b"\0\0\0\x18ftypisom", "video/mp4"),
        (b"RIFF\0\0\0\0AVI ", "application/octet-stream"),
    ];
    for (bytes, media) in cases {
        assert_eq!(sniffed(bytes), media, "{bytes:?}");
    }
}

#[test]
fn media_of_the_other_kind_or_no_media_is_refused() {
    let png = json!(STANDARD.encode(PNG));
    assert_eq!(sent(Audio, &png), Err("`of` is an image (`image/png`), not audio".to_owned()));
    let wav = json!("data:audio/wav;base64,UklGRg==");
    assert_eq!(sent(Image, &wav), Err("`of` is audio (`audio/wav`), not an image".to_owned()));
    let refused = "`of` is not an image: give a data URL, an http(s) URL or base64".to_owned();
    for of in
        [json!("not base64!"), json!(42), Value::Null, json!("data:image/png,raw"), json!("data:image/png;base64,%%")]
    {
        assert_eq!(sent(Image, &of), Err(refused.clone()), "{of}");
    }
}
