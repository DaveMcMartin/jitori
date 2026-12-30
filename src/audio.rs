use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

const PATH_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

pub fn audio_url(base_url: &str, audio_path: &str) -> String {
    let path = audio_path.trim_start_matches('/');
    if path.is_empty() {
        return String::new();
    }
    let encoded = utf8_percent_encode(path, PATH_SET).to_string();
    format!("{}/{}", base_url.trim_end_matches('/'), encoded)
}

pub fn audio_filename(sentence_id: &str) -> String {
    format!("jitori_audio_{sentence_id}.mp3")
}
