use std::sync::Arc;

use askama::Template;
use axum::Router;
use axum::body::Body;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rust_embed::RustEmbed;
use serde::Deserialize;
use sqlx::SqlitePool;
use tower_http::compression::CompressionLayer;

use crate::audio::{audio_filename, audio_url};
use crate::config::Config;
use crate::dictionary::{
    DictionaryEntry, DictionaryLanguage, KanjiEntry, get_kanji, is_kanji, is_kanji_query,
    search_dictionary, search_kanji_in_query,
};
use crate::error::AppError;
use crate::language::{AnalyzedWord, Language};
use crate::sentences::{StoredSentence, search_sentences};

const SENTENCE_PAGE_LIMIT: i64 = 80;
const DICTIONARY_PAGE_LIMIT: i64 = 25;
const MAX_QUERY_CHARS: usize = 200;

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub config: Arc<Config>,
    pub language: Arc<Language>,
}

impl AppState {
    pub fn new(db: SqlitePool, config: Config, language: Arc<Language>) -> Result<Self, AppError> {
        config.validate()?;
        Ok(Self {
            db,
            config: Arc::new(config),
            language,
        })
    }
}

#[derive(RustEmbed)]
#[folder = "public/"]
struct Assets;

mod filters {
    use super::Assets;
    use askama::{Result, Values};
    use sha2::{Digest, Sha256};

    #[askama::filter_fn]
    pub fn asset(path: &str, _: &dyn Values) -> Result<String> {
        let path = path.trim_start_matches('/');
        let data = Assets::get(path)
            .map(|file| file.data.into_owned())
            .unwrap_or_default();
        let digest = Sha256::digest(&data);
        Ok(format!("/{path}?v={}", hex::encode(&digest[..8])))
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(index_page))
        .route("/about", get(about_page))
        .route("/kanji/{literal}", get(kanji_page))
        .fallback(fallback)
        .layer(CompressionLayer::new())
        .layer(middleware::from_fn_with_state(state.clone(), secure))
        .with_state(state)
}

async fn secure(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let method = req.method().clone();
    if method != Method::GET
        && method != Method::HEAD
        && method != Method::OPTIONS
        && let Some(origin) = req
            .headers()
            .get(header::ORIGIN)
            .and_then(|value| value.to_str().ok())
        && origin != state.config.origin()
    {
        return secure_headers(
            (StatusCode::FORBIDDEN, "Cross-origin request blocked").into_response(),
        );
    }
    secure_headers(next.run(req).await)
}

fn secure_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        "permissions-policy",
        HeaderValue::from_static("camera=(), microphone=(), geolocation=(), payment=()"),
    );
    headers.insert(
        "cross-origin-opener-policy",
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        "strict-transport-security",
        HeaderValue::from_static("max-age=31536000; includeSubDomains"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self' http://127.0.0.1:* http://localhost:* http://[::1]:*; media-src 'self' http: https:; worker-src 'self' blob:; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
        ),
    );
    response
}

#[derive(Deserialize)]
struct PageQuery {
    q: Option<String>,
    lang: Option<String>,
}

#[derive(Deserialize)]
struct KanjiQuery {
    fragment: Option<String>,
}

#[derive(Clone)]
struct EntryView {
    primary_kanji: String,
    primary_reading: String,
    gloss: String,
    parts_label: String,
    export_word: String,
}

#[derive(Clone)]
struct KanjiChip {
    literal: String,
    meaning: String,
}

struct SentenceChar {
    text: String,
    kanji: bool,
}

struct SentenceView {
    chars: Vec<SentenceChar>,
    sentence: String,
    highlighted: String,
    translation: String,
    export_word: String,
    export_definition: String,
    audio_url: String,
    audio_filename: String,
}

struct KanjiMeta {
    label: String,
    value: String,
}

struct KanjiSection {
    label: String,
    value: String,
}

#[derive(Template)]
#[template(path = "index.html")]
struct IndexTemplate {
    origin: String,
    q: String,
    lang: String,
    lang_en: bool,
    lang_jp: bool,
    en_href: String,
    jp_href: String,
    has_query: bool,
    has_expansion: bool,
    expansion_part_of_speech: String,
    expansion_base_form: String,
    expansion_has_base: bool,
    expansion_terms: Vec<String>,
    entries: Vec<EntryView>,
    kanji: Vec<KanjiChip>,
    results: Vec<SentenceView>,
    status: String,
    error: String,
}

#[derive(Template)]
#[template(path = "about.html")]
struct AboutTemplate {
    origin: String,
}

#[derive(Template)]
#[template(path = "kanji.html")]
struct KanjiTemplate {
    origin: String,
    literal: String,
    has_kanji: bool,
    kanji_meta: Vec<KanjiMeta>,
    kanji_sections: Vec<KanjiSection>,
}

#[derive(Template)]
#[template(path = "kanji_fragment.html")]
struct KanjiFragmentTemplate {
    literal: String,
    has_kanji: bool,
    kanji_meta: Vec<KanjiMeta>,
    kanji_sections: Vec<KanjiSection>,
}

#[derive(Template)]
#[template(path = "not_found.html")]
struct NotFoundTemplate {
    origin: String,
}

fn search_href(query: &str, language: DictionaryLanguage) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    if !query.is_empty() {
        serializer.append_pair("q", query);
    }
    serializer.append_pair("lang", language.as_str());
    format!("/?{}", serializer.finish())
}

fn entry_views(entries: Vec<DictionaryEntry>) -> Vec<EntryView> {
    entries
        .into_iter()
        .map(|entry| {
            let export_word = entry.display_word().to_string();
            EntryView {
                primary_kanji: entry.primary_kanji,
                primary_reading: entry.primary_reading,
                gloss: entry.gloss,
                parts_label: match entry.parts_of_speech.is_empty() {
                    true => "Unknown".into(),
                    false => entry.parts_of_speech.join(" · "),
                },
                export_word,
            }
        })
        .collect()
}

fn kanji_chips(entries: Vec<KanjiEntry>) -> Vec<KanjiChip> {
    entries
        .into_iter()
        .map(|entry| KanjiChip {
            literal: entry.literal,
            meaning: entry
                .meanings
                .first()
                .cloned()
                .unwrap_or_else(|| "No meaning".into()),
        })
        .collect()
}

fn sentence_view(
    sentence: StoredSentence,
    language: &Language,
    highlight_words: &[AnalyzedWord],
    export_word: &str,
    export_definition: &str,
    audio_base_url: &str,
) -> SentenceView {
    let chars = sentence
        .sentence
        .chars()
        .map(|character| SentenceChar {
            text: character.to_string(),
            kanji: is_kanji(character),
        })
        .collect();
    SentenceView {
        chars,
        highlighted: language.highlight(&sentence.sentence, highlight_words),
        sentence: sentence.sentence,
        translation: sentence.translation,
        export_word: export_word.to_string(),
        export_definition: export_definition.to_string(),
        audio_url: audio_url(audio_base_url, &sentence.audio_path),
        audio_filename: audio_filename(&sentence.id),
    }
}

async fn index_page(
    State(state): State<AppState>,
    Query(query): Query<PageQuery>,
) -> Result<Response, AppError> {
    let submitted = query.q.is_some();
    let raw_query = query.q.unwrap_or_default().trim().to_string();
    let query_too_long = raw_query.chars().count() > MAX_QUERY_CHARS;
    let q: String = raw_query.chars().take(MAX_QUERY_CHARS).collect();
    let language = DictionaryLanguage::from_query(query.lang.as_deref());
    let has_query = !q.is_empty() && !query_too_long;
    let mut status = String::new();
    let mut error = String::new();
    if query_too_long {
        error = format!("Search queries are limited to {MAX_QUERY_CHARS} characters.");
    } else if submitted && !has_query {
        error = "Type a word to search.".into();
    }

    let mut entries = Vec::new();
    let mut kanji = Vec::new();
    let mut results = Vec::new();
    let mut has_expansion = false;
    let mut expansion_part_of_speech = String::new();
    let mut expansion_base_form = String::new();
    let mut expansion_has_base = false;
    let mut expansion_terms = Vec::new();

    if has_query {
        let expansion = state.language.expand(&q);
        let sentence_results = search_sentences(&state.db, &expansion, SENTENCE_PAGE_LIMIT).await?;
        let detected_word = if expansion.base_form.is_empty() {
            q.clone()
        } else {
            expansion.base_form.clone()
        };
        let dictionary_entries =
            search_dictionary(&state.db, &expansion, DICTIONARY_PAGE_LIMIT, language).await?;
        let kanji_entries = search_kanji_in_query(&state.db, &q).await?;
        if sentence_results.is_empty() {
            status = "No matching sentences found.".into();
        }
        let mut definition = format!("Part of speech: {}", expansion.part_of_speech.as_str());
        let definition_expansion = if detected_word == expansion.normalized_query {
            expansion.clone()
        } else {
            state.language.expand(&detected_word)
        };
        if let Some(first) = search_dictionary(&state.db, &definition_expansion, 1, language)
            .await?
            .first()
        {
            definition = first.gloss.clone();
        }
        let highlight_words = expansion.highlight_words.clone();
        has_expansion = !expansion.terms.is_empty();
        expansion_part_of_speech = expansion.part_of_speech.as_str().to_string();
        expansion_has_base = !expansion.base_form.is_empty();
        expansion_base_form = expansion.base_form;
        expansion_terms = expansion.terms.into_iter().take(16).collect();
        entries = entry_views(dictionary_entries);
        kanji = kanji_chips(kanji_entries);
        results = sentence_results
            .into_iter()
            .map(|sentence| {
                sentence_view(
                    sentence,
                    &state.language,
                    &highlight_words,
                    &detected_word,
                    &definition,
                    &state.config.audio_base_url,
                )
            })
            .collect();
    }

    Ok(render(IndexTemplate {
        origin: state.config.origin(),
        q: q.clone(),
        lang: language.as_str().into(),
        lang_en: language == DictionaryLanguage::En,
        lang_jp: language == DictionaryLanguage::Jp,
        en_href: search_href(&q, DictionaryLanguage::En),
        jp_href: search_href(&q, DictionaryLanguage::Jp),
        has_query,
        has_expansion,
        expansion_part_of_speech,
        expansion_base_form,
        expansion_has_base,
        expansion_terms,
        entries,
        kanji,
        results,
        status,
        error,
    }))
}

async fn about_page(State(state): State<AppState>) -> Response {
    render(AboutTemplate {
        origin: state.config.origin(),
    })
}

async fn kanji_page(
    State(state): State<AppState>,
    Path(literal): Path<String>,
    Query(query): Query<KanjiQuery>,
) -> Response {
    if !is_kanji_query(&literal) {
        return not_found(&state);
    }
    let entry = match get_kanji(&state.db, &literal).await {
        Ok(entry) => entry,
        Err(error) => return error.into_response(),
    };
    let has_kanji = entry.is_some();
    let kanji_meta = entry.as_ref().map_or_else(Vec::new, |entry| {
        vec![
            KanjiMeta {
                label: "Strokes".into(),
                value: entry
                    .stroke_count
                    .map_or_else(|| "n/a".into(), |value| value.to_string()),
            },
            KanjiMeta {
                label: "JLPT".into(),
                value: entry
                    .jlpt
                    .map_or_else(|| "n/a".into(), |value| value.to_string()),
            },
            KanjiMeta {
                label: "Grade".into(),
                value: entry
                    .grade
                    .map_or_else(|| "n/a".into(), |value| value.to_string()),
            },
            KanjiMeta {
                label: "Frequency".into(),
                value: entry
                    .frequency
                    .map_or_else(|| "n/a".into(), |value| value.to_string()),
            },
        ]
    });
    let kanji_sections = entry.as_ref().map_or_else(Vec::new, |entry| {
        let label = |values: &[String]| {
            if values.is_empty() {
                "n/a".to_string()
            } else {
                values.join(" · ")
            }
        };
        vec![
            KanjiSection {
                label: "Meanings".into(),
                value: label(&entry.meanings),
            },
            KanjiSection {
                label: "On readings".into(),
                value: label(&entry.on_readings),
            },
            KanjiSection {
                label: "Kun readings".into(),
                value: label(&entry.kun_readings),
            },
            KanjiSection {
                label: "Nanori".into(),
                value: label(&entry.nanori),
            },
        ]
    });
    if query.fragment.is_some() {
        render(KanjiFragmentTemplate {
            literal,
            has_kanji,
            kanji_meta,
            kanji_sections,
        })
    } else {
        render(KanjiTemplate {
            origin: state.config.origin(),
            literal,
            has_kanji,
            kanji_meta,
            kanji_sections,
        })
    }
}

async fn fallback(State(state): State<AppState>, req: Request) -> Response {
    if req.method() != Method::GET && req.method() != Method::HEAD {
        return (StatusCode::METHOD_NOT_ALLOWED, "Method not allowed").into_response();
    }
    let path = req.uri().path().trim_start_matches('/');
    if !path.is_empty()
        && !path.ends_with(".html")
        && let Some(file) = Assets::get(path)
    {
        return static_file(path, file.data.as_ref());
    }
    not_found(&state)
}

fn render(template: impl Template) -> Response {
    match template.render() {
        Ok(body) => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            body,
        )
            .into_response(),
        Err(error) => {
            tracing::error!(%error, "template render failed");
            (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong").into_response()
        }
    }
}

fn not_found(state: &AppState) -> Response {
    let mut response = render(NotFoundTemplate {
        origin: state.config.origin(),
    });
    *response.status_mut() = StatusCode::NOT_FOUND;
    response
}

fn static_file(path: &str, bytes: &[u8]) -> Response {
    let mime = mime_guess::from_path(path)
        .first_raw()
        .unwrap_or("application/octet-stream");
    let cache = if path.starts_with("css/") || path.starts_with("js/") {
        "public, max-age=31536000, immutable"
    } else {
        "public, max-age=86400"
    };
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_str(mime)
                    .unwrap_or(HeaderValue::from_static("application/octet-stream")),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static(cache)),
        ],
        Body::from(bytes.to_vec()),
    )
        .into_response()
}

pub fn rel_path(path: &str) -> &str {
    path.trim_start_matches('/')
}
