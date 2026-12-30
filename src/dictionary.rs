use std::collections::HashSet;

use sqlx::{FromRow, SqlitePool};

use crate::error::AppError;
use crate::gloss::parse_gloss;
use crate::language::QueryExpansion;

pub const DEFAULT_DICTIONARY_LIMIT: i64 = 20;
pub const MAX_DICTIONARY_LIMIT: i64 = 50;
const KANJI_SEARCH_LIMIT: i64 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DictionaryLanguage {
    En,
    Jp,
}

impl DictionaryLanguage {
    pub fn from_query(value: Option<&str>) -> Self {
        match value {
            Some("jp") => Self::Jp,
            _ => Self::En,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Jp => "jp",
        }
    }
}

pub fn is_dictionary_language(value: &str) -> bool {
    matches!(value, "en" | "jp")
}

pub fn normalize_dictionary_limit(value: Option<i64>) -> i64 {
    value
        .unwrap_or(DEFAULT_DICTIONARY_LIMIT)
        .clamp(1, MAX_DICTIONARY_LIMIT)
}

fn split_field(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictionaryEntry {
    pub ent_seq: i64,
    pub primary_kanji: String,
    pub primary_reading: String,
    pub gloss: String,
    pub parts_of_speech: Vec<String>,
}

impl DictionaryEntry {
    pub fn display_word(&self) -> &str {
        if self.primary_kanji.is_empty() {
            &self.primary_reading
        } else {
            &self.primary_kanji
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KanjiEntry {
    pub literal: String,
    pub grade: Option<i64>,
    pub jlpt: Option<i64>,
    pub stroke_count: Option<i64>,
    pub frequency: Option<i64>,
    pub on_readings: Vec<String>,
    pub kun_readings: Vec<String>,
    pub nanori: Vec<String>,
    pub meanings: Vec<String>,
}

#[derive(FromRow)]
struct DictionaryRow {
    ent_seq: i64,
    primary_kanji: String,
    primary_reading: String,
    gloss: String,
    parts_of_speech: String,
}

#[derive(FromRow)]
struct WiktionaryRow {
    id: i64,
    primary_kanji: String,
    primary_reading: String,
    definition: String,
    parts_of_speech: String,
}

#[derive(FromRow)]
struct KanjiRow {
    literal: String,
    grade: Option<i64>,
    jlpt: Option<i64>,
    stroke_count: Option<i64>,
    frequency: Option<i64>,
    on_readings: String,
    kun_readings: String,
    nanori: String,
    meanings: String,
}

fn map_kanji_row(row: KanjiRow) -> KanjiEntry {
    KanjiEntry {
        literal: row.literal,
        grade: row.grade,
        jlpt: row.jlpt,
        stroke_count: row.stroke_count,
        frequency: row.frequency,
        on_readings: split_field(&row.on_readings),
        kun_readings: split_field(&row.kun_readings),
        nanori: split_field(&row.nanori),
        meanings: split_field(&row.meanings),
    }
}

fn map_dictionary_row(row: DictionaryRow) -> DictionaryEntry {
    DictionaryEntry {
        ent_seq: row.ent_seq,
        primary_kanji: row.primary_kanji,
        primary_reading: row.primary_reading,
        gloss: parse_gloss(&row.gloss),
        parts_of_speech: split_field(&row.parts_of_speech),
    }
}

fn map_wiktionary_row(row: WiktionaryRow) -> DictionaryEntry {
    DictionaryEntry {
        ent_seq: row.id,
        primary_kanji: row.primary_kanji,
        primary_reading: row.primary_reading,
        gloss: row.definition,
        parts_of_speech: split_field(&row.parts_of_speech),
    }
}

pub async fn search_dictionary(
    pool: &SqlitePool,
    expansion: &QueryExpansion,
    limit: i64,
    language: DictionaryLanguage,
) -> Result<Vec<DictionaryEntry>, AppError> {
    let normalized = expansion.normalized_query.as_str();
    if normalized.is_empty() {
        return Ok(Vec::new());
    }
    let base_form = if expansion.base_form.is_empty() {
        normalized.to_string()
    } else {
        expansion.base_form.clone()
    };
    let limit = normalize_dictionary_limit(Some(limit));
    let end_term = format!("{normalized}\u{FFFF}");
    let end_base_form = format!("{base_form}\u{FFFF}");
    if language == DictionaryLanguage::Jp {
        let rows = sqlx::query_as::<_, WiktionaryRow>(
            "SELECT e.id, e.primary_kanji, e.primary_reading, e.definition, e.parts_of_speech
             FROM wiktionary_entry e
             WHERE e.primary_kanji >= ? AND e.primary_kanji < ?
                OR e.primary_reading >= ? AND e.primary_reading < ?
                OR e.id IN (SELECT entry_id FROM wiktionary_term WHERE term >= ? AND term < ?)
             ORDER BY length(e.primary_kanji) ASC, e.id ASC
             LIMIT ?",
        )
        .bind(&base_form)
        .bind(&end_base_form)
        .bind(&base_form)
        .bind(&end_base_form)
        .bind(normalized)
        .bind(&end_term)
        .bind(limit)
        .fetch_all(pool)
        .await?;
        return Ok(rows.into_iter().map(map_wiktionary_row).collect());
    }
    let rows = sqlx::query_as::<_, DictionaryRow>(
        "SELECT e.ent_seq, e.primary_kanji, e.primary_reading, e.gloss, e.parts_of_speech
         FROM jmdict_entry e
         WHERE e.primary_kanji >= ? AND e.primary_kanji < ?
            OR e.primary_reading >= ? AND e.primary_reading < ?
            OR e.ent_seq IN (SELECT ent_seq FROM jmdict_term WHERE term >= ? AND term < ?)
         ORDER BY length(e.primary_kanji) ASC, e.ent_seq ASC
         LIMIT ?",
    )
    .bind(&base_form)
    .bind(&end_base_form)
    .bind(&base_form)
    .bind(&end_base_form)
    .bind(normalized)
    .bind(&end_term)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_dictionary_row).collect())
}

pub fn is_kanji(character: char) -> bool {
    ('\u{3400}'..='\u{9FFF}').contains(&character)
}

pub async fn search_kanji(
    pool: &SqlitePool,
    query: &str,
    limit: i64,
) -> Result<Vec<KanjiEntry>, AppError> {
    let mut seen = HashSet::new();
    let unique: Vec<String> = query
        .trim()
        .chars()
        .filter(|character| is_kanji(*character))
        .filter(|character| seen.insert(*character))
        .take(normalize_dictionary_limit(Some(limit)) as usize)
        .map(|character| character.to_string())
        .collect();
    if unique.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = std::iter::repeat_n("?", unique.len())
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT literal, grade, jlpt, stroke_count, frequency, on_readings, kun_readings, nanori, meanings
         FROM kanjidict_entry
         WHERE literal IN ({placeholders})
         ORDER BY literal ASC"
    );
    let mut statement = sqlx::query_as::<_, KanjiRow>(sqlx::AssertSqlSafe(sql));
    for literal in &unique {
        statement = statement.bind(literal);
    }
    let rows = statement.fetch_all(pool).await?;
    Ok(rows.into_iter().map(map_kanji_row).collect())
}

pub async fn search_kanji_in_query(
    pool: &SqlitePool,
    query: &str,
) -> Result<Vec<KanjiEntry>, AppError> {
    search_kanji(pool, query, KANJI_SEARCH_LIMIT).await
}

pub async fn get_kanji(pool: &SqlitePool, literal: &str) -> Result<Option<KanjiEntry>, AppError> {
    let mut chars = literal.chars();
    let Some(character) = chars.next() else {
        return Ok(None);
    };
    if chars.next().is_some() || !is_kanji(character) {
        return Ok(None);
    }
    let row = sqlx::query_as::<_, KanjiRow>(
        "SELECT literal, grade, jlpt, stroke_count, frequency, on_readings, kun_readings, nanori, meanings
         FROM kanjidict_entry WHERE literal = ? LIMIT 1",
    )
    .bind(literal)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_kanji_row))
}

pub fn is_kanji_query(value: &str) -> bool {
    let mut chars = value.chars();
    chars.next().is_some_and(is_kanji) && chars.next().is_none()
}
