# Jitori - Japanese Sentence Bank

A Japanese sentence search application with conjugation-aware lookup, audio playback, a dictionary sidebar, and Anki export.

- **Sentences**: real Japanese sentences with audio from the [Ankidrone Sentence Pack](https://tatsumoto.neocities.org/blog/ankidrone-sentence-pack) by Tatsumoto.
- **Dictionary**: JMdict and KANJIDIC entries, plus Japanese Wiktionary definitions.
- **Japanese analysis**: queries are tokenized with the bundled MeCab port (`mecab_rs` + IPADIC). Multi-word queries require every content word, and conjugations are expanded from MeCab conjugation classes, including ウ音便 te/ta forms such as `問うて` and honorific godan verbs.
- **Search index**: SQLite FTS5 trigram indexes sentence, word, and translation. Text is indexed with a separator between characters, so the same index handles one-character and two-character terms as well as longer queries.
- **Anki**: export directly to Anki through AnkiConnect.

![Jitori Screenshot](./public/screenshot.jpeg)

## Local development

You only need Rust stable to run the app.

```sh
cargo run --bin jitori
```

Open http://localhost:8080. On the first debug run, Jitori creates `jitori.sqlite` and seeds it from `data/seed_dev.sql`; release builds never auto-seed. Try `食べました`, `本を読みました`, or `料理`, switch the dictionary between EN and JP, and open a kanji link. 

```sh
cargo test
python3 -m unittest discover -s scripts -p "test_*.py"
scripts/check-notices
cargo audit
```

To reset the local database:

```sh
python3 scripts/seed_dev_db.py --reset
```

The server runs migrations and seeds development data automatically. The script is only needed when you want a clean reseed without deleting the file yourself.

### Configuration

| Variable | Default | Purpose |
|---|---|---|
| `LISTEN_ADDR` | `127.0.0.1:8080` | HTTP listen address |
| `DATABASE_PATH` | `jitori.sqlite` | SQLite database file; must be absolute in production |
| `DATABASE_URL` | derived from `DATABASE_PATH` | Overrides `DATABASE_PATH` |
| `APP_ORIGIN` | local development | Public origin, e.g. `https://jitori.example`; enables production checks |
| `AUDIO_BASE_URL` | legacy Jitori storage URL | Public base URL for audio objects |
| `MECAB_CACHE_DIR` | platform cache directory | Writable directory for the bundled IPADIC dictionary; set this in production if the service user has no cache directory |

Audio files are never served by the Rust server. The database stores each object key in `sentence.audio_path`, and the app builds `AUDIO_BASE_URL/<key>` at render time. Move files to another bucket or CDN by keeping the keys and changing `AUDIO_BASE_URL`.

Anki settings are stored in the browser's `localStorage` as JSON. The previous encrypted value was not secret, so existing users need to enter their Anki setup once.

## Full data

Full data imports use Python 3.12+ and write directly to SQLite. Install `zstandard` for compressed Anki decks and Wiktionary dumps:

```sh
python3 -m pip install -r scripts/requirements.txt
```

```sh
python3 scripts/download_sentence_audio.py
python3 scripts/import_sentences.py --db jitori.sqlite
python3 scripts/import_dictionaries.py --db jitori.sqlite
python3 scripts/import_wiktionary.py data/wiktionary/kaikki.org-dictionary-Japanese.jsonl.gz --db jitori.sqlite
```

Upload `data/audio/` to your object storage under the same relative keys. The upload is intentionally left to your storage tooling.

See [docs/data-pipeline.md](docs/data-pipeline.md) for source files, migration from the old Cloudflare database, and verification steps. Full third-party license texts are in [public/THIRD_PARTY_NOTICES.txt](public/THIRD_PARTY_NOTICES.txt) and are served at `/THIRD_PARTY_NOTICES.txt`.

## Deploy

```sh
cargo build --release --bin jitori
```

Run `target/release/jitori` behind a reverse proxy, point it at an absolute `DATABASE_PATH`, and set `APP_ORIGIN` and `AUDIO_BASE_URL`. There is no Node build step and no separate worker or cron process.

## Credits

- **Ankidrone Sentence Pack** — Tatsumoto.
- **JMdict / KANJIDIC** — Electronic Dictionary Research and Development Group.
- **Japanese Wiktionary definitions** — Kaikki / Wiktextract, CC BY-SA 4.0.
- **MeCab / mecab_rs / IPADIC** — Japanese morphological analysis; `mecab_rs` is BSD-3-Clause and the bundled IPADIC dictionary is NAIST-2003.
- **Lucide icons** — ISC license.

## License

See [LICENSE.txt](LICENSE.txt).
