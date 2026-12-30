use std::sync::{Arc, OnceLock};

use jitori::audio::{audio_filename, audio_url};
use jitori::dictionary::{DictionaryLanguage, is_dictionary_language, normalize_dictionary_limit};
use jitori::gloss::parse_gloss;
use jitori::language::{Language, PartOfSpeech};
use jitori::sentences::normalize_search_limit;
use jitori::word_forms::highlight_target_word;
use serde_json::Value;

fn language() -> Arc<Language> {
    static LANGUAGE: OnceLock<Arc<Language>> = OnceLock::new();
    LANGUAGE
        .get_or_init(|| Arc::new(Language::load(None).unwrap()))
        .clone()
}

fn assert_terms_contain(terms: &[String], expected: &[&str]) {
    for term in expected {
        assert!(
            terms.iter().any(|value| value == term),
            "missing term {term}"
        );
    }
}

#[test]
fn stable_single_word_expansions_match_typescript_fixture() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/parity.json")).unwrap();
    let expansions = fixture["expansions"].as_object().unwrap();
    let language = language();
    let stable = [
        "食べました",
        "食べなかった",
        "書きません",
        "飲まなかった",
        "話して",
        "読んだ",
        "泳いで",
        "行った",
        "高かった",
        "勉強した",
        "勉強しました",
        "勉強しなかった",
        "食べる",
        "書く",
        "読む",
        "行く",
        "勉強する",
        "高い",
        "面白い",
        "学校",
        "帰る",
        "来る",
        "来た",
        "食べられる",
    ];
    for query in stable {
        let expected = &expansions[query];
        let actual = serde_json::to_value(language.expand(query)).unwrap();
        assert_eq!(&actual, expected, "expansion mismatch for {query}");
    }
}

#[test]
fn highlighting_matches_typescript_fixture() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/parity.json")).unwrap();
    for case in fixture["highlights"].as_array().unwrap() {
        let sentence = case["sentence"].as_str().unwrap();
        let word = case["word"].as_str().unwrap();
        let expected = case["result"].as_str().unwrap();
        assert_eq!(
            highlight_target_word(sentence, word),
            expected,
            "highlight mismatch for {sentence} / {word}"
        );
    }
}

#[test]
fn gloss_parsing_matches_typescript_fixture() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/gloss.json")).unwrap();
    for case in fixture.as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let expected = case["output"].as_str().unwrap();
        assert_eq!(parse_gloss(input), expected, "gloss mismatch for {input}");
    }
}

#[test]
fn mecab_analysis_fixes_inflected_forms_and_classification() {
    let language = language();
    for (query, base, part_of_speech) in [
        ("食べました", "食べる", PartOfSpeech::Verb),
        ("書きません", "書く", PartOfSpeech::Verb),
        ("読んだ", "読む", PartOfSpeech::Verb),
        ("行った", "行く", PartOfSpeech::Verb),
        ("高かった", "高い", PartOfSpeech::Adjective),
        ("面白くない", "面白い", PartOfSpeech::Adjective),
        ("勉強しました", "勉強する", PartOfSpeech::Verb),
        ("勉強しなかった", "勉強する", PartOfSpeech::Verb),
        ("存在しない", "存在する", PartOfSpeech::Verb),
        ("静か", "静か", PartOfSpeech::Adjective),
        ("きれい", "きれい", PartOfSpeech::Adjective),
        ("した", "する", PartOfSpeech::Verb),
        ("きた", "くる", PartOfSpeech::Verb),
        ("される", "する", PartOfSpeech::Verb),
        ("食べてください", "食べる", PartOfSpeech::Verb),
    ] {
        let expansion = language.expand(query);
        assert_eq!(expansion.base_form, base, "base form for {query}");
        assert_eq!(
            expansion.part_of_speech, part_of_speech,
            "part of speech for {query}"
        );
        assert!(expansion.terms.iter().any(|term| term == query));
    }

    assert_terms_contain(
        &language.expand("面白くない").terms,
        &["面白い", "面白かった", "面白くない"],
    );
    assert_terms_contain(
        &language.expand("食べてください").terms,
        &["食べる", "食べて", "食べます"],
    );
    assert_eq!(
        language.expand("hello").part_of_speech,
        PartOfSpeech::Unknown
    );
    assert_eq!(language.expand("hello").terms, vec!["hello".to_string()]);
    assert!(language.expand("  ").terms.is_empty());
}

#[test]
fn multi_word_queries_become_ordered_search_groups() {
    let language = language();

    let reading = language.expand("本を読む");
    assert_eq!(reading.base_form, "読む");
    assert_eq!(reading.part_of_speech, PartOfSpeech::Verb);
    assert_eq!(reading.groups.len(), 2);
    assert_terms_contain(&reading.groups[0], &["本", "本です"]);
    assert_terms_contain(&reading.groups[1], &["読む", "読みます", "読んだ"]);
    assert_eq!(
        reading
            .highlight_words
            .iter()
            .map(|word| word.base.as_str())
            .collect::<Vec<_>>(),
        vec!["本", "読む"]
    );
    assert_eq!(
        language.highlight("本を読みました。", &reading.highlight_words),
        "<span style=\"color: rgb(0, 170, 0);\">本</span>を<span style=\"color: rgb(0, 170, 0);\">読みました</span>。"
    );

    let studying = language.expand("日本語を勉強しています");
    assert_eq!(studying.base_form, "勉強する");
    assert_eq!(studying.groups.len(), 2);
    assert_terms_contain(&studying.groups[0], &["日本語"]);
    assert_terms_contain(
        &studying.groups[1],
        &["勉強する", "勉強しています", "勉強した"],
    );

    let liking = language.expand("猫が好きです");
    assert_eq!(liking.base_form, "好き");
    assert_eq!(liking.part_of_speech, PartOfSpeech::Adjective);
    assert_eq!(liking.groups.len(), 2);
    assert_terms_contain(&liking.groups[0], &["猫"]);
    assert_terms_contain(&liking.groups[1], &["好き", "好きです", "好きな", "好きで"]);

    let quiet = language.expand("静か");
    assert_eq!(
        language.highlight("彼は静かに部屋を出た。", &quiet.highlight_words),
        "彼は<span style=\"color: rgb(0, 170, 0);\">静か</span>に部屋を出た。"
    );

    for (query, expected_term, rejected_term) in [
        ("きれい", "きれいな", "きれく"),
        ("嫌い", "嫌いな", "嫌って"),
    ] {
        let expansion = language.expand(query);
        assert_eq!(expansion.base_form, query);
        assert_eq!(expansion.part_of_speech, PartOfSpeech::Adjective);
        assert_terms_contain(&expansion.terms, &[expected_term]);
        assert!(!expansion.terms.contains(&rejected_term.to_string()));
    }
}

#[test]
fn godan_conjugation_classes_drive_te_and_ta_forms() {
    let language = language();
    assert_terms_contain(&language.expand("書く").terms, &["書いて", "書いた"]);
    assert_terms_contain(&language.expand("行く").terms, &["行って", "行った"]);
    assert_terms_contain(&language.expand("泳ぐ").terms, &["泳いで", "泳いだ"]);
    assert_terms_contain(&language.expand("話す").terms, &["話して", "話した"]);
    assert_terms_contain(&language.expand("読む").terms, &["読んで", "読んだ"]);
    assert_terms_contain(&language.expand("帰る").terms, &["帰って", "帰った"]);
    assert_terms_contain(&language.expand("帰る").terms, &["帰ります", "帰らない"]);
    assert!(
        !language
            .expand("帰る")
            .terms
            .contains(&"帰ない".to_string())
    );
    for (verb, te, ta) in [
        ("問う", "問うて", "問うた"),
        ("請う", "請うて", "請うた"),
        ("乞う", "乞うて", "乞うた"),
        ("厭う", "厭うて", "厭うた"),
        ("恋う", "恋うて", "恋うた"),
    ] {
        let expansion = language.expand(verb);
        assert_terms_contain(&expansion.terms, &[te, ta]);
    }
    assert_eq!(
        highlight_target_word("彼は理由を問うてみた。", "問う"),
        "彼は理由を<span style=\"color: rgb(0, 170, 0);\">問うて</span>みた。"
    );
    let ask = language.expand("問う");
    assert_eq!(
        language.highlight("彼は理由を問うた。", &ask.highlight_words),
        "彼は理由を<span style=\"color: rgb(0, 170, 0);\">問うた</span>。"
    );
    assert_terms_contain(
        &language.expand("くださる").terms,
        &["くださいます", "くださって"],
    );
    assert_terms_contain(
        &language.expand("おっしゃる").terms,
        &["おっしゃいます", "おっしゃって"],
    );
    assert!(
        !language
            .expand("学校")
            .terms
            .contains(&"学校る".to_string())
    );
    assert!(
        !language
            .expand("食べる")
            .terms
            .contains(&"食ぶ".to_string())
    );
}

#[test]
fn limits_and_languages_match_previous_rules() {
    assert_eq!(normalize_search_limit(None), 25);
    assert_eq!(normalize_search_limit(Some(0)), 1);
    assert_eq!(normalize_search_limit(Some(-10)), 1);
    assert_eq!(normalize_search_limit(Some(150)), 100);
    assert_eq!(normalize_search_limit(Some(50)), 50);

    assert_eq!(normalize_dictionary_limit(None), 20);
    assert_eq!(normalize_dictionary_limit(Some(0)), 1);
    assert_eq!(normalize_dictionary_limit(Some(-5)), 1);
    assert_eq!(normalize_dictionary_limit(Some(100)), 50);
    assert_eq!(normalize_dictionary_limit(Some(30)), 30);

    assert_eq!(DictionaryLanguage::from_query(None), DictionaryLanguage::En);
    assert_eq!(
        DictionaryLanguage::from_query(Some("invalid")),
        DictionaryLanguage::En
    );
    assert_eq!(
        DictionaryLanguage::from_query(Some("jp")),
        DictionaryLanguage::Jp
    );
    assert!(is_dictionary_language("en"));
    assert!(is_dictionary_language("jp"));
    assert!(!is_dictionary_language("ja"));
}

#[test]
fn audio_urls_use_configured_base_and_encode_paths() {
    assert_eq!(
        audio_url("https://audio.example/", "NDL_0001_Male.ogg"),
        "https://audio.example/NDL_0001_Male.ogg"
    );
    assert_eq!(
        audio_url("https://audio.example", "/folder/日本語 file.ogg"),
        "https://audio.example/folder/%E6%97%A5%E6%9C%AC%E8%AA%9E%20file.ogg"
    );
    assert_eq!(audio_url("https://audio.example", ""), "");
    assert_eq!(audio_filename("abc"), "jitori_audio_abc.mp3");
}
