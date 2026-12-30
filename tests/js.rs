use boa_engine::Context;
use boa_engine::ast::scope::Scope;
use boa_engine::interner::Interner;
use boa_engine::parser::{Parser, Source};

fn parse(source: &[u8]) -> Result<(), String> {
    let mut interner = Interner::new();
    Parser::new(Source::from_bytes(source))
        .parse_script(&Scope::new_global(), &mut interner)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn context_with_app() -> Context {
    let mut context = Context::default();
    let source = std::fs::read("public/js/app.js").unwrap();
    context.eval(Source::from_bytes(source.as_slice())).unwrap();
    context
}

fn eval_string(context: &mut Context, source: &str) -> String {
    context
        .eval(Source::from_bytes(format!("{{ {source} }}").as_bytes()))
        .unwrap()
        .as_string()
        .unwrap()
        .to_std_string_escaped()
}

#[test]
fn first_party_javascript_parses_without_node() {
    let mut paths = std::fs::read_dir("public/js")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "js"))
        .collect::<Vec<_>>();
    paths.sort();
    assert!(!paths.is_empty());
    for path in paths {
        let source = std::fs::read(&path).unwrap();
        if let Err(error) = parse(&source) {
            panic!("{}: {error}", path.display());
        }
    }
}

#[test]
fn javascript_check_rejects_invalid_syntax() {
    assert!(parse(b"const = ;").is_err());
}

#[test]
fn config_normalization_keeps_known_fields_and_defaults() {
    let mut context = context_with_app();
    let json = eval_string(
        &mut context,
        r#"JSON.stringify(normalizeConfig({ url: ' http://localhost:9999 ', deckName: 'Deck', fields: { word: 'Word', bogus: 'x' }, extra: true }))"#,
    );
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["url"], " http://localhost:9999 ");
    assert_eq!(value["deckName"], "Deck");
    assert_eq!(value["noteType"], "");
    assert_eq!(value["fields"]["word"], "Word");
    assert_eq!(value["fields"]["sentence"], "");
    assert_eq!(value["fields"]["audio"], "");
    assert!(value["fields"].get("bogus").is_none());
    assert!(value.get("extra").is_none());

    let fallback = eval_string(&mut context, "JSON.stringify(normalizeConfig(null))");
    let fallback: serde_json::Value = serde_json::from_str(&fallback).unwrap();
    assert_eq!(fallback["url"], "http://127.0.0.1:8765");
    assert_eq!(fallback["highlightTargetWord"], false);
}

#[test]
fn anki_payload_uses_only_configured_fields() {
    let mut context = context_with_app();
    let json = eval_string(
        &mut context,
        r#"
        const config = normalizeConfig({
          deckName: 'Japanese',
          noteType: 'Sentence',
          fields: { sentence: 'Front', translation: 'Back', word: 'Word', wordDefinition: 'Definition', audio: 'Audio' }
        });
        const note = {
          sentence: '食べる', translation: 'to eat', word: '食べる', wordDefinition: 'to eat',
          audioUrl: 'https://audio.test/1.ogg', audioFilename: 'jitori_audio_1.mp3'
        };
        JSON.stringify(buildAddNote(config, note));
        "#,
    );
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["deckName"], "Japanese");
    assert_eq!(value["modelName"], "Sentence");
    assert_eq!(value["fields"]["Front"], "食べる");
    assert_eq!(value["fields"]["Back"], "to eat");
    assert_eq!(value["fields"]["Word"], "食べる");
    assert_eq!(value["fields"]["Definition"], "to eat");
    assert!(value["fields"].get("Audio").is_none());
    assert_eq!(value["audio"][0]["url"], "https://audio.test/1.ogg");
    assert_eq!(value["audio"][0]["filename"], "jitori_audio_1.mp3");
    assert_eq!(value["audio"][0]["fields"][0], "Audio");

    let without_audio = eval_string(
        &mut context,
        r#"
        const plain = normalizeConfig({ deckName: 'Deck', noteType: 'Model', fields: { word: 'Word' } });
        JSON.stringify(buildAddNote(plain, { word: '猫', audioUrl: 'https://audio.test/1.ogg', audioFilename: 'a.mp3' }));
        "#,
    );
    let plain: serde_json::Value = serde_json::from_str(&without_audio).unwrap();
    assert!(plain.get("audio").is_none());
    assert_eq!(plain["fields"]["Word"], "猫");
    assert_eq!(plain["fields"].as_object().unwrap().len(), 1);
}

#[test]
fn duplicate_query_and_highlight_selection_match_previous_behavior() {
    let mut context = context_with_app();
    let query = eval_string(
        &mut context,
        r#"
        const config = normalizeConfig({ deckName: 'TestDeck', fields: { word: 'Word' } });
        buildDuplicateQuery(config, 'Hello');
        "#,
    );
    assert_eq!(query, "deck:\"TestDeck\" \"Word:Hello\"");

    let notes = eval_string(
        &mut context,
        r#"
        const button = { dataset: {
          sentence: '毎日勉強しています。',
          sentenceHighlighted: '毎日<span style="color: rgb(0, 170, 0);">勉強しています</span>。',
          translation: 'I study every day.', word: '勉強する', wordDefinition: 'to study',
          audioUrl: 'https://audio.test/1.ogg', audioFilename: 'a.mp3'
        } };
        const off = normalizeConfig({ highlightTargetWord: false });
        const on = normalizeConfig({ highlightTargetWord: true });
        JSON.stringify([noteFromButton(button, off), noteFromButton(button, on)]);
        "#,
    );
    let value: serde_json::Value = serde_json::from_str(&notes).unwrap();
    assert_eq!(value[0]["sentence"], "毎日勉強しています。");
    assert!(
        value[1]["sentence"]
            .as_str()
            .unwrap()
            .starts_with("毎日<span")
    );
    assert_eq!(value[1]["translation"], "I study every day.");
    assert_eq!(value[1]["audioUrl"], "https://audio.test/1.ogg");
    assert_eq!(value[1]["word"], "勉強する");

    let word_button = eval_string(
        &mut context,
        r#"
        const button = { dataset: { sentence: '食べる', translation: '', word: '食べる', wordDefinition: 'to eat' } };
        JSON.stringify(noteFromButton(button, normalizeConfig(null)));
        "#,
    );
    let word: serde_json::Value = serde_json::from_str(&word_button).unwrap();
    assert_eq!(word["sentence"], "食べる");
    assert_eq!(word["audioUrl"], "");
}
