# Agent Instructions for Jitori

This document outlines the architecture, coding standards, and workflows for the Jitori project. All agents working on this codebase must adhere to these guidelines.

## Core Mandates
- **Follow Clean Code practices and SOLID principles.**
- **NO CODE COMMENTS.** Code must be self-documenting through clear naming and small, focused functions.

## Tech Stack
- **Backend:** Rust with Axum, Askama templates, and Tokio.
- **Database:** SQLite via `sqlx`.
- **Frontend:** Server-rendered Askama templates, one plain CSS file, and one small vanilla ES module in `public/js/app.js`.
- **Storage:** External object storage for audio; the app only builds URLs from `AUDIO_BASE_URL`.
- **Testing:** Cargo tests, Boa-based JavaScript tests, and Python `unittest` for data scripts.
- **Japanese NLP:** `mecab_rs` with the bundled IPADIC dictionary for tokenization and conjugation classes.
- **Data Pipeline:** Python 3.12+ scripts writing directly to SQLite.

## Coding Standards

### Rust
- Use Rust 2024 edition and idiomatic Rust.
- Keep database values in snake_case rows and map to explicit application structs.
- Use parameterized SQL; wrap dynamic SQL built only from fixed fragments with `sqlx::AssertSqlSafe`.
- Prefer small, focused modules. Current modules live in `src/`: `web`, `sentences`, `dictionary`, `language`, `word_forms`, `gloss`, `audio`, `config`, `db`, `error`.
- Run `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `cargo audit`.

### Templates, CSS, and JavaScript
- Use Askama auto-escaping; never bypass it for user data.
- Keep new browser behavior in `public/js/app.js` unless a separate module is clearly warranted.
- No npm, Node, or frontend build step. Assets are embedded with `rust-embed`.
- JavaScript tests run through Boa in `tests/js.rs`; keep pure helpers testable without a DOM.
- Respect the Content Security Policy in `src/web.rs`: no inline scripts or style attributes.

### Python
- Follow PEP 8 style guidelines.
- Use `snake_case` for variables and functions.
- Use type hints for function signatures.
- Prefer `pathlib` over `os.path`.
- Use `scripts/sqlite_store.py` for database connections and schema bootstrap.

### Database
- Use snake_case for table and column names.
- The schema is `migrations/0001_init.sql`.
- Audio storage keys live in `sentence.audio_path`; do not store bucket-specific public URLs in the database.
- Python importers create the schema if needed. The Rust server detects an existing imported schema and records the migration as applied.

## Architecture

### Search and dictionary
- `language.rs` wraps `mecab_rs` + IPADIC. It tokenizes queries, merges `サ変` nouns with `する`, derives word classes from MeCab features, builds one search group per content word, and highlights all content words. `Language` is loaded once at startup and shared in `AppState`.
- `word_forms.rs` turns a base form plus a `WordClass` into searchable conjugations and highlight forms. Pure helper tests keep the old highlighting behavior; MeCab supplies the real word classes at runtime.
- `gloss.rs` parses legacy JMdict/Wiktionary gloss structures at read time. It also has a parity fixture.
- `sentences.rs` requires every query group to match and ORs the forms inside each group. All searchable terms use the `sentence_fts` FTS5 trigram index (migrations `0002` and `0003`, kept in sync by triggers). Indexed text separates every character with `|` and fields with `char(30)`, so one-character and two-character terms work through the same index. `dictionary.rs` uses the primary base form for dictionary lookup.
- Server-rendered search is `GET /?q=...&lang=en|jp`. Kanji details are `GET /kanji/{literal}` with `?fragment=1` for the dialog.

### Frontend behavior
- Search submits as a normal form; language switching is a link.
- Anki export uses browser JavaScript because AnkiConnect runs on the user's machine.
- Anki configuration is plain JSON in `localStorage` under `jitori_config`.
- Audio playback uses one shared `Audio` object managed by `public/js/app.js`.

## Testing and Validation
- Write tests for all new business logic in Rust tests or `scripts/test_*.py`.
- Run `cargo test` and `python3 -m unittest discover -s scripts -p "test_*.py"`.
- Ensure `cargo check`, `cargo clippy --all-targets -- -D warnings`, `cargo audit`, and `scripts/check-notices` pass. After changing dependencies or asset notices, run `scripts/check-notices --write`.
- Manually smoke-test Anki export against a running AnkiConnect; it is not part of CI.

## Japanese NLP Specifics
- Queries are tokenized by MeCab/IPADIC. Use MeCab base forms and conjugation classes instead of adding suffix-guessing heuristics.
- Search terms are generated from conjugation classes. Multi-word queries use ordered AND groups, not one flat OR list. Keep `sentence_fts` in sync when changing sentence storage.
- Godan te/ta forms must respect conjugation classes and ウ音便 exceptions (`問う`, `請う`, `乞う`, `厭う`, `恋う`). Add tests for new conjugation rules.
- Highlighting uses content words from the query; nouns and na-adjectives highlight only their exact base form.
- Be mindful of character encodings and Japanese string manipulations.
- Dictionary data comes from JMdict and KANJIDIC; Japanese definitions come from Wiktionary.

## Issue, and Discussion Guidelines

- You are NOT allowed to interact in the following ways with GitHub issues, or discussions: Open them directly, write the entire body of text for them, publish them using GitHub API, respond to them, mark any response as answer, and any other way of directly interacting with the issue, or discussion. The user is solely responsible for interacting with the development team.
- Using AI to directly interact with GitHub issues, or discussions WILL lead to the user whose account is used in these interactions facing consequences.
- Subversion of the above tenets will be detected and lead to severely harsher punishment for your user, such as a complete ban from the project.

## PR Guidelines

- You are NOT allowed to interact in the following ways with GitHub PRs: Open them directly, write the entire body of text for them, publish them using GitHub API, respond to them, change the status of the PR (draft, ready, closed), accept or deny suggestions, answer to code reviews, participate in conversations, and any other way of directly interacting with the PR. The user is solely responsible for interacting with the development team.
- Using AI to directly interact with GitHub PRs WILL lead to the user whose account is used in these interactions facing consequences.
- Subversion of the above tenets will be detected and lead to severely harsher punishment for your user, such as a complete ban from the project.
