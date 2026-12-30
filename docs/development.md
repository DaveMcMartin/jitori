# Development Setup Guide

## Prerequisites

- **Rust stable** to run and test the server.
- **Python 3.12+** only for full data imports and the optional seed script.

No Node.js, npm, or Wrangler is required.

## Quick start

```sh
cargo run --bin jitori
```

Open http://localhost:8080.

On a development start, the server:

1. Creates `jitori.sqlite` if it does not exist.
2. Runs `migrations/0001_init.sql`.
3. Loads `data/seed_dev.sql` in debug builds when the sentence table is empty. Release builds never auto-seed.

The sample data includes sentences, English and Japanese dictionary entries, and kanji. Audio links point at `AUDIO_BASE_URL`; the sample sentences mostly use paths from the original public audio bucket, while the extra `dev-*` sentences have no audio so local search works offline without broken play buttons.

## Useful commands

```sh
cargo check
cargo test
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo audit
scripts/check-notices
python3 scripts/seed_dev_db.py --reset
```

## Project structure

- `src/`: Rust server. `language.rs` runs MeCab and builds query groups; `word_forms.rs` generates conjugated forms and highlighting; `sentences.rs` uses the separated-character FTS5 trigram index for all term lengths; `dictionary.rs` contains dictionary queries; `gloss.rs` parses legacy gloss data; `web.rs` renders pages.
- `templates/`: Askama templates and inline SVG icon symbols.
- `public/`: Embedded CSS, JavaScript, icons, and images.
- `migrations/`: SQLite schema migration.
- `scripts/`: Python data tooling and tests.
- `data/seed_dev.sql`: development sample data.
- `tests/`: parity fixtures, HTTP integration tests, and JavaScript tests run with Boa.

## Editing guidance

- The browser JavaScript lives in `public/js/app.js` and only handles AnkiConnect, localStorage config, audio playback, and the kanji `<dialog>`.
- Search, dictionary lookup, kanji details, and highlighting are rendered by Rust.
- Rust tests include parity fixtures from the previous TypeScript logic, plus MeCab-based tests for classification, conjugation classes, and multi-word search groups.
- The first development run expands the bundled IPADIC dictionary into the platform cache. Set `MECAB_CACHE_DIR` to choose a different writable directory.
- AnkiConnect is external to the app; export behavior is verified with unit tests plus a manual test against a running Anki instance.
