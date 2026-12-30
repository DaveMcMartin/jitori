use std::path::Path;
use std::sync::Arc;

use mecab_rs::{Dictionary, NodeKind, Tagger, bundled};
use serde::Serialize;

use crate::error::AppError;
use crate::word_forms::{self, GodanClass, VerbClass, WordClass};

const MAX_QUERY_WORDS: usize = 8;
const MAX_TERMS: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PartOfSpeech {
    Noun,
    Verb,
    Adjective,
    Unknown,
}

impl PartOfSpeech {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Noun => "noun",
            Self::Verb => "verb",
            Self::Adjective => "adjective",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalyzedWord {
    pub base: String,
    pub part_of_speech: PartOfSpeech,
    pub class: WordClass,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryExpansion {
    pub normalized_query: String,
    pub base_form: String,
    pub part_of_speech: PartOfSpeech,
    pub terms: Vec<String>,
    #[serde(skip)]
    pub groups: Vec<Vec<String>>,
    #[serde(skip)]
    pub highlight_words: Vec<AnalyzedWord>,
}

impl QueryExpansion {
    pub fn empty() -> Self {
        Self {
            normalized_query: String::new(),
            base_form: String::new(),
            part_of_speech: PartOfSpeech::Unknown,
            terms: Vec::new(),
            groups: Vec::new(),
            highlight_words: Vec::new(),
        }
    }

    fn single(normalized_query: String, base_form: String) -> Self {
        let word = AnalyzedWord {
            base: base_form.clone(),
            part_of_speech: PartOfSpeech::Unknown,
            class: WordClass::Other,
        };
        Self {
            normalized_query,
            base_form: base_form.clone(),
            part_of_speech: PartOfSpeech::Unknown,
            terms: vec![base_form.clone()],
            groups: vec![vec![base_form]],
            highlight_words: vec![word],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokenKind {
    Verb,
    IAdjective,
    NaAdjective,
    Noun,
    Adverb,
    Particle,
    Auxiliary,
    Other,
}

#[derive(Clone, Debug)]
struct Token {
    base: String,
    kind: TokenKind,
    conjugation_type: String,
    sahen_noun: bool,
}

pub struct Language {
    dictionary: Arc<Dictionary>,
}

fn contains_japanese(value: &str) -> bool {
    value.chars().any(|ch| {
        ('\u{3040}'..='\u{30ff}').contains(&ch) || ('\u{3400}'..='\u{9fff}').contains(&ch)
    })
}

fn unique(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    values
        .into_iter()
        .filter(|value| !value.is_empty() && seen.insert(value.clone()))
        .collect()
}

fn token_kind(pos: &str, pos1: &str, pos2: &str) -> (TokenKind, bool) {
    let independent = !matches!(pos1, "非自立" | "接尾");
    let sahen_noun = pos == "名詞" && pos1 == "サ変接続";
    let na_adjective = pos == "名詞" && (pos1 == "形容動詞語幹" || pos2 == "形容動詞語幹");
    let kind = match pos {
        "動詞" if independent => TokenKind::Verb,
        "形容詞" if independent => TokenKind::IAdjective,
        "名詞" if na_adjective && independent => TokenKind::NaAdjective,
        "名詞" if independent => TokenKind::Noun,
        "副詞" => TokenKind::Adverb,
        "助詞" => TokenKind::Particle,
        "助動詞" | "記号" | "空白" => TokenKind::Auxiliary,
        "名詞" | "動詞" | "形容詞" => TokenKind::Auxiliary,
        _ => TokenKind::Other,
    };
    (kind, sahen_noun)
}

fn verb_class(base: &str, conjugation_type: &str) -> VerbClass {
    if base == "する" || base.ends_with("する") || conjugation_type.contains("サ変") {
        return VerbClass::Suru;
    }
    if base == "くる"
        || base == "来る"
        || base.ends_with("来る")
        || conjugation_type.contains("カ変")
    {
        return VerbClass::Kuru;
    }
    if conjugation_type.starts_with("一段") {
        return VerbClass::Ichidan;
    }
    if conjugation_type.starts_with("五段")
        && let Some(godan) = GodanClass::from_base(base, conjugation_type)
    {
        return VerbClass::Godan(godan);
    }
    match word_forms::guess_word_class(base) {
        WordClass::Verb(class) => class,
        _ => VerbClass::Ichidan,
    }
}

fn word_class(token: &Token) -> WordClass {
    match token.kind {
        TokenKind::Verb => WordClass::Verb(verb_class(&token.base, &token.conjugation_type)),
        TokenKind::IAdjective => WordClass::IAdjective,
        TokenKind::NaAdjective => WordClass::NaAdjective,
        TokenKind::Noun => WordClass::Noun,
        TokenKind::Adverb | TokenKind::Other => WordClass::Other,
        TokenKind::Particle | TokenKind::Auxiliary => WordClass::Other,
    }
}

fn analyzed_word(base: String, kind: TokenKind, class: WordClass) -> AnalyzedWord {
    let part_of_speech = match kind {
        TokenKind::Verb => PartOfSpeech::Verb,
        TokenKind::IAdjective | TokenKind::NaAdjective => PartOfSpeech::Adjective,
        TokenKind::Noun => PartOfSpeech::Noun,
        _ => PartOfSpeech::Unknown,
    };
    AnalyzedWord {
        base,
        part_of_speech,
        class,
    }
}

impl Language {
    pub fn load(cache_dir: Option<&Path>) -> Result<Self, AppError> {
        let dictionary = match cache_dir {
            Some(directory) => bundled::IPADIC.open_in(directory),
            None => bundled::IPADIC.open(),
        }
        .map_err(|error| {
            tracing::error!(%error, "failed to load the IPADIC dictionary");
            AppError::internal()
        })?;
        Ok(Self {
            dictionary: Arc::new(dictionary),
        })
    }

    fn raw_tokens(&self, text: &str) -> Vec<Token> {
        let mut tagger = Tagger::new(Arc::clone(&self.dictionary));
        let Ok(nodes) = tagger.parse(text) else {
            return Vec::new();
        };
        let mut tokens = Vec::new();
        for node in nodes {
            if matches!(node.kind(), NodeKind::Bos | NodeKind::Eos) {
                continue;
            }
            let feature = node.feature().to_string();
            let fields: Vec<&str> = feature.split(',').collect();
            let pos = fields.first().copied().unwrap_or("");
            let pos1 = fields.get(1).copied().unwrap_or("*");
            let pos2 = fields.get(2).copied().unwrap_or("*");
            let conjugation_type = fields.get(4).copied().unwrap_or("*").to_string();
            let base = fields
                .get(6)
                .copied()
                .filter(|value| !value.is_empty() && *value != "*")
                .unwrap_or(node.surface())
                .to_string();
            let (mut kind, sahen_noun) = token_kind(pos, pos1, pos2);
            let base = if kind == TokenKind::Verb && node.surface() == "嫌い" && base == "嫌う"
            {
                kind = TokenKind::NaAdjective;
                "嫌い".to_string()
            } else {
                base
            };
            tokens.push(Token {
                base,
                kind,
                conjugation_type,
                sahen_noun,
            });
        }
        tokens
    }

    fn content_words(&self, text: &str) -> Vec<AnalyzedWord> {
        let tokens = self.raw_tokens(text);
        let mut words = Vec::new();
        let mut index = 0;
        while index < tokens.len() {
            let token = &tokens[index];
            if token.sahen_noun
                && let Some(next) = tokens.get(index + 1)
                && next.kind == TokenKind::Verb
                && next.base == "する"
            {
                let base = format!("{}する", token.base);
                words.push(AnalyzedWord {
                    base,
                    part_of_speech: PartOfSpeech::Verb,
                    class: WordClass::Verb(VerbClass::Suru),
                });
                index += 2;
                continue;
            }
            if !matches!(token.kind, TokenKind::Particle | TokenKind::Auxiliary) {
                words.push(analyzed_word(
                    token.base.clone(),
                    token.kind,
                    word_class(token),
                ));
            }
            index += 1;
        }
        words.truncate(MAX_QUERY_WORDS);
        words
    }

    pub fn expand(&self, query: &str) -> QueryExpansion {
        let normalized_query = query.trim().to_string();
        if normalized_query.is_empty() {
            return QueryExpansion::empty();
        }
        if !contains_japanese(&normalized_query) {
            return QueryExpansion::single(normalized_query.clone(), normalized_query);
        }
        let words = self.content_words(&normalized_query);
        if words.is_empty() {
            return QueryExpansion::single(normalized_query.clone(), normalized_query);
        }
        let primary_index = words
            .iter()
            .rposition(|word| {
                matches!(
                    word.part_of_speech,
                    PartOfSpeech::Verb | PartOfSpeech::Adjective
                )
            })
            .unwrap_or(words.len() - 1);
        let primary = words[primary_index].clone();
        let groups: Vec<Vec<String>> = words
            .iter()
            .map(|word| word_forms::build_forms(&word.base, word.class))
            .collect();
        let mut terms = unique(
            std::iter::once(normalized_query.clone()).chain(groups.iter().flatten().cloned()),
        );
        terms.truncate(MAX_TERMS);
        QueryExpansion {
            normalized_query,
            base_form: primary.base,
            part_of_speech: primary.part_of_speech,
            terms,
            groups,
            highlight_words: words,
        }
    }

    pub fn highlight(&self, sentence: &str, words: &[AnalyzedWord]) -> String {
        let form_sets: Vec<Vec<String>> = words
            .iter()
            .map(|word| word_forms::highlight_forms(&word.base, word.class))
            .collect();
        word_forms::highlight_with_forms(sentence, &form_sets)
    }
}
