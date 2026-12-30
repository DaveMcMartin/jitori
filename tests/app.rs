use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use jitori::Config;
use jitori::db;
use jitori::language::Language;
use jitori::web::{self, AppState};
use sqlx::SqlitePool;
use std::sync::{Arc, OnceLock};
use tempfile::TempDir;
use tower::ServiceExt;

fn test_language() -> Arc<Language> {
    static LANGUAGE: OnceLock<Arc<Language>> = OnceLock::new();
    LANGUAGE
        .get_or_init(|| Arc::new(Language::load(None).unwrap()))
        .clone()
}

struct TestApp {
    router: axum::Router,
    pool: SqlitePool,
    _dir: TempDir,
}

async fn test_app() -> TestApp {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jitori.sqlite");
    let database_url = format!("sqlite://{}?mode=rwc", path.display());
    let pool = db::connect(&database_url, 1).await.unwrap();
    db::migrate(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("../data/seed_dev.sql"))
        .execute(&pool)
        .await
        .unwrap();
    let config = Config {
        database_url,
        listen_addr: "127.0.0.1:0".into(),
        app_origin: None,
        audio_base_url: "https://audio.test".into(),
        mecab_cache_dir: None,
    };
    let router = web::router(AppState::new(pool.clone(), config, test_language()).unwrap());
    TestApp {
        router,
        pool,
        _dir: dir,
    }
}

async fn get(app: &TestApp, uri: &str) -> (StatusCode, String, axum::http::HeaderMap) {
    let response = app
        .router
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(bytes.to_vec()).unwrap(), headers)
}

#[tokio::test]
async fn imported_schema_is_baselined_without_recreating_tables() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("imported.sqlite");
    let pool = db::connect(&format!("sqlite://{}?mode=rwc", path.display()), 1)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../migrations/0001_init.sql"))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO sentence (id, source, audio_path, sentence, translation, sentence_length)
         VALUES ('imported', 'test', 'one.ogg', '猫だ。', 'It is a cat.', 3)",
    )
    .execute(&pool)
    .await
    .unwrap();
    db::migrate(&pool).await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sentence")
        .fetch_one(&pool)
        .await
        .unwrap();
    let versions: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations ORDER BY version")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(count, 1);
    assert_eq!(versions, vec![1, 2, 3]);
}

#[tokio::test]
async fn home_page_renders_the_search_shell() {
    let app = test_app().await;
    let (status, body, headers) = get(&app, "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("Jitori Sentence Bank"));
    assert!(body.contains("Search to see your sentence list here."));
    assert!(!body.contains("Type a word to search."));
    assert!(body.contains("Enter a search term to see dictionary definitions here."));
    let csp = headers
        .get(header::CONTENT_SECURITY_POLICY)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(csp.contains("script-src 'self'"));
    assert_eq!(
        headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
        "nosniff"
    );
}

#[tokio::test]
async fn empty_search_submission_reports_an_error() {
    let app = test_app().await;
    let (status, body, _) = get(&app, "/?q=").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("Type a word to search."));
}

#[tokio::test]
async fn conjugation_search_renders_results_dictionary_and_anki_data() {
    let app = test_app().await;
    let (status, body, _) = get(
        &app,
        "/?q=%E5%8B%89%E5%BC%B7%E3%81%97%E3%81%BE%E3%81%97%E3%81%9F&lang=en",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("Detected <strong>verb</strong> · base form <strong>勉強する</strong>"));
    assert!(body.contains("毎日日本語を勉強しています。"));
    assert!(body.contains("data-word=\"勉強する\""));
    assert!(body.contains("data-word-definition=\"to study; to learn\""));
    assert!(body.contains("data-sentence-highlighted=\"毎日日本語を&#60;span style=&#34;color: rgb(0, 170, 0);&#34;&#62;勉強しています&#60;/span&#62;。\""));
    assert!(body.contains("class=\"entry-kanji\">勉強する</p>"));
    assert!(body.contains("class=\"lang-option active\" href=\"/?q=%E5%8B%89%E5%BC%B7%E3%81%97%E3%81%BE%E3%81%97%E3%81%9F&#38;lang=en\""));
}

#[tokio::test]
async fn japanese_dictionary_language_uses_wiktionary() {
    let app = test_app().await;
    let (status, body, _) = get(
        &app,
        "/?q=%E9%A3%9F%E3%81%B9%E3%81%BE%E3%81%97%E3%81%9F&lang=jp",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("食物を口に入れてかむ。"));
    assert!(body.contains("lang=jp\" aria-current=\"true\">JP</a>"));
    assert!(body.contains("昨日、美味しいパンを食べました。"));
    assert!(body.contains("data-word-definition=\"食物を口に入れてかむ。\""));
}

#[tokio::test]
async fn audio_urls_come_from_configuration() {
    let app = test_app().await;
    let (status, body, _) = get(&app, "/?q=%E5%A5%A5").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("data-audio-url=\"https://audio.test/NDL_0002_Male.ogg\""));
    assert!(body.contains("href=\"https://audio.test/NDL_0002_Male.ogg\""));
    assert!(body.contains(
        "data-audio-filename=\"jitori_audio_b59fa94b5770124112f53cce3bc0637c248e8faf.mp3\""
    ));
}

#[tokio::test]
async fn multi_word_search_requires_every_content_word() {
    let app = test_app().await;
    for (id, sentence, translation) in [
        ("reading", "本を読みました。", "I read the book."),
        ("buying", "本を買いました。", "I bought the book."),
        ("alone", "読みました。", "I read it."),
    ] {
        sqlx::query(
            "INSERT INTO sentence (id, source, audio_path, sentence, translation, sentence_length)
             VALUES (?, 'test', '', ?, ?, ?)",
        )
        .bind(id)
        .bind(sentence)
        .bind(translation)
        .bind(sentence.chars().count() as i64)
        .execute(&app.pool)
        .await
        .unwrap();
    }
    let (status, body, _) = get(
        &app,
        "/?q=%E6%9C%AC%E3%82%92%E8%AA%AD%E3%81%BF%E3%81%BE%E3%81%97%E3%81%9F",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("Detected <strong>verb</strong> · base form <strong>読む</strong>"));
    assert!(body.contains("本を読みました。"));
    assert!(body.contains("I read the book."));
    assert!(!body.contains("I bought the book."));
    assert!(!body.contains("I read it."));
    assert!(body.contains("data-word=\"読む\""));
    assert!(body.contains(
        "data-sentence-highlighted=\"&#60;span style=&#34;color: rgb(0, 170, 0);&#34;&#62;本&#60;/span&#62;を&#60;span style=&#34;color: rgb(0, 170, 0);&#34;&#62;読みました&#60;/span&#62;。\""
    ));
}

#[tokio::test]
async fn sentence_search_index_tracks_updates_and_deletes() {
    let app = test_app().await;
    sqlx::query(
        "INSERT INTO sentence (id, source, audio_path, sentence, translation, sentence_length)
         VALUES ('indexed', 'test', '', 'ゼンジツテスト。', 'A unique search sentence.', 8)",
    )
    .execute(&app.pool)
    .await
    .unwrap();
    let (_, body, _) = get(
        &app,
        "/?q=%E3%82%BC%E3%83%B3%E3%82%B8%E3%83%84%E3%83%86%E3%82%B9%E3%83%88",
    )
    .await;
    assert!(body.contains("A unique search sentence."));

    sqlx::query("UPDATE sentence SET sentence = 'ベツノテスト。' WHERE id = 'indexed'")
        .execute(&app.pool)
        .await
        .unwrap();
    let (_, old_body, _) = get(
        &app,
        "/?q=%E3%82%BC%E3%83%B3%E3%82%B8%E3%83%84%E3%83%86%E3%82%B9%E3%83%88",
    )
    .await;
    assert!(!old_body.contains("A unique search sentence."));
    let (_, new_body, _) = get(
        &app,
        "/?q=%E3%83%99%E3%83%84%E3%83%8E%E3%83%86%E3%82%B9%E3%83%88",
    )
    .await;
    assert!(new_body.contains("A unique search sentence."));

    sqlx::query("DELETE FROM sentence WHERE id = 'indexed'")
        .execute(&app.pool)
        .await
        .unwrap();
    let (_, deleted_body, _) = get(
        &app,
        "/?q=%E3%83%99%E3%83%84%E3%83%8E%E3%83%86%E3%82%B9%E3%83%88",
    )
    .await;
    assert!(!deleted_body.contains("A unique search sentence."));
}

#[tokio::test]
async fn oversized_queries_are_rejected_before_searching() {
    let app = test_app().await;
    let query = "あ".repeat(201);
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let (status, body, _) = get(&app, &format!("/?q={encoded}")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("Search queries are limited to 200 characters."));
    assert!(!body.contains("Detected <strong>"));
    assert!(!body.contains("sentence-card"));
}

#[tokio::test]
async fn static_assets_reject_non_read_methods() {
    let app = test_app().await;
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/css/app.css")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn no_match_search_reports_empty_state() {
    let app = test_app().await;
    let (status, body, _) = get(&app, "/?q=%E5%AD%98%E5%9C%A8%E3%81%97%E3%81%AA%E3%81%84").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("No matching sentences found."));
    assert!(body.contains("No dictionary matches found for"));
}

#[tokio::test]
async fn kanji_lookup_supports_fragment_and_full_page() {
    let app = test_app().await;
    let (status, fragment, _) = get(&app, "/kanji/%E9%A3%9F?fragment=1").await;
    assert_eq!(status, StatusCode::OK);
    assert!(!fragment.contains("<!doctype html>"));
    assert!(fragment.contains("Strokes: 9"));
    assert!(fragment.contains("eat · food"));
    assert!(fragment.contains("Kun readings"));

    let (status, page, _) = get(&app, "/kanji/%E9%A3%9F").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("<!doctype html>"));
    assert!(page.contains("Back to search"));
    assert!(page.contains("Strokes: 9"));

    let (status, missing, _) = get(&app, "/kanji/%E9%BE%98?fragment=1").await;
    assert_eq!(status, StatusCode::OK);
    assert!(missing.contains("not found in our records"));

    let (status, _, _) = get(&app, "/kanji/not-kanji").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn user_content_is_html_escaped() {
    let app = test_app().await;
    sqlx::query(
        "INSERT INTO sentence (id, source, audio_path, sentence, translation, sentence_length)
         VALUES ('xss', 'test', '', '<script>alert(1)</script>テスト', '<b>bold</b>', 3)",
    )
    .execute(&app.pool)
    .await
    .unwrap();
    let (status, body, _) = get(&app, "/?q=%E3%83%86%E3%82%B9%E3%83%88").await;
    assert_eq!(status, StatusCode::OK);
    assert!(!body.contains("<script>alert(1)</script>"));
    assert!(body.contains("&#60;script&#62;alert(1)&#60;/script&#62;"));
    assert!(body.contains("&#60;b&#62;bold&#60;/b&#62;"));
}

#[tokio::test]
async fn about_static_assets_and_missing_pages() {
    let app = test_app().await;
    let (status, body, _) = get(&app, "/about").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("About Jitori"));
    assert!(body.contains("Rust with Axum"));
    assert!(body.contains("href=\"/THIRD_PARTY_NOTICES.txt\""));

    let (status, notices, headers) = get(&app, "/THIRD_PARTY_NOTICES.txt").await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("text/plain")
    );
    assert!(notices.contains("THIRD-PARTY NOTICES"));
    assert!(notices.contains("NAIST-2003"));

    let (status, css, headers) = get(&app, "/css/app.css").await;
    assert_eq!(status, StatusCode::OK);
    assert!(css.contains(".layout"));
    assert!(
        headers
            .get(header::CACHE_CONTROL)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("immutable")
    );

    let (status, body, _) = get(&app, "/missing-page").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body.contains("Page not found"));
}
