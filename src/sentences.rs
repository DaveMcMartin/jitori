use sqlx::{FromRow, SqlitePool};

use crate::error::AppError;
use crate::language::QueryExpansion;

pub const DEFAULT_SENTENCE_LIMIT: i64 = 25;
pub const MAX_SENTENCE_LIMIT: i64 = 100;
const FIELD_SEPARATOR: char = '\u{1e}';

#[derive(Clone, Debug, FromRow, PartialEq, Eq)]
pub struct StoredSentence {
    pub id: String,
    pub source: String,
    pub audio_path: String,
    pub sentence: String,
    pub translation: String,
    pub word: String,
    pub word_definition: String,
    pub created_at: String,
}

pub fn normalize_search_limit(value: Option<i64>) -> i64 {
    value
        .unwrap_or(DEFAULT_SENTENCE_LIMIT)
        .clamp(1, MAX_SENTENCE_LIMIT)
}

fn transform_term(term: &str) -> Option<String> {
    if term.contains(FIELD_SEPARATOR) || term.is_empty() {
        return None;
    }
    let chars: Vec<String> = term.chars().map(|ch| ch.to_string()).collect();
    Some(format!("|{}|", chars.join("|")))
}

fn fts_expression(terms: &[String]) -> Option<String> {
    let phrases: Vec<String> = terms
        .iter()
        .filter_map(|term| transform_term(term))
        .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
        .collect();
    (!phrases.is_empty()).then(|| format!("({})", phrases.join(" OR ")))
}

fn build_group(group: &[String]) -> Option<(String, String)> {
    let expression = fts_expression(group)?;
    Some((
        "rowid IN (SELECT rowid FROM sentence_fts WHERE sentence_fts MATCH ?)".to_string(),
        expression,
    ))
}

pub async fn search_sentences(
    pool: &SqlitePool,
    expansion: &QueryExpansion,
    limit: i64,
) -> Result<Vec<StoredSentence>, AppError> {
    if expansion.normalized_query.is_empty() || expansion.groups.is_empty() {
        return Ok(Vec::new());
    }
    let limit = normalize_search_limit(Some(limit));
    let mut clauses = Vec::with_capacity(expansion.groups.len());
    let mut binds = Vec::new();
    for group in &expansion.groups {
        if let Some((clause, bind)) = build_group(group) {
            clauses.push(clause);
            binds.push(bind);
        }
    }
    if clauses.is_empty() {
        return Ok(Vec::new());
    }
    let sql = format!(
        "SELECT id, source, audio_path, sentence, translation, word, word_definition, created_at
         FROM sentence
         WHERE {}
         ORDER BY sentence_length ASC, sentence ASC
         LIMIT ?",
        clauses.join(" AND ")
    );
    let mut statement = sqlx::query_as::<_, StoredSentence>(sqlx::AssertSqlSafe(sql));
    for bind in binds {
        statement = statement.bind(bind);
    }
    let results = statement.bind(limit).fetch_all(pool).await?;
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fts_expression_transforms_short_and_quoted_terms() {
        assert_eq!(
            fts_expression(&["本".to_string(), "本だ".to_string()]),
            Some("(\"|本|\" OR \"|本|だ|\")".to_string())
        );
        assert_eq!(
            fts_expression(&["say \"hi\"".to_string()]),
            Some("(\"|s|a|y| |\"\"|h|i|\"\"|\")".to_string())
        );
        assert_eq!(fts_expression(&[]), None);
        assert_eq!(fts_expression(&["bad\u{1e}term".to_string()]), None);
    }
}
