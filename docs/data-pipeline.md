# Data Pipeline

Jitori uses a single SQLite database and serves audio from external object storage. The Rust server only reads the database at runtime.

## 1. Source data

Place these files in the project root:

- **Ankidrone Sentence Pack V4.apkg** — sentences and audio.
- **JMdict_english.zip** — JMdict, XML or Yomitan format.
- **KANJIDIC_english.zip** — KANJIDIC2, XML or Yomitan format.
- **Kaikki Japanese Wiktionary export** — JSONL or JSONL.GZ.

## 2. Prepare the database

The Python importers create the schema from `migrations/0001_init.sql` if the database file is new. When the Rust server later opens that database, it detects the existing schema and records the migration as applied without recreating tables.

```sh
python3 -m pip install -r scripts/requirements.txt
```

### Sentences

```sh
python3 scripts/import_sentences.py --input "Ankidrone Sentence Pack V4.apkg" --db jitori.sqlite
```

The importer stores `audio_path` as the object key and computes `sentence_length`. It no longer stores a full audio URL. The server's later migrations build the `sentence_fts` FTS5 trigram index and add triggers that keep it synchronized on future imports. Because the FTS index is keyed by SQLite rowid, run `sqlite3 jitori.sqlite < scripts/rebuild_search_index.sql` after manually running `VACUUM` on the database.

### Dictionaries and kanji

```sh
python3 scripts/import_dictionaries.py --jmdict-zip JMdict_english.zip --kanjidict-zip KANJIDIC_english.zip --db jitori.sqlite
```

Use `--scope jmdict` or `--scope kanjidict` to import only one source.

### Japanese Wiktionary

```sh
python3 scripts/import_wiktionary.py data/wiktionary/kaikki.org-dictionary-Japanese.jsonl.gz --db jitori.sqlite
```

Duplicate entry IDs are replaced, and each import starts from a clean Wiktionary table.

## 3. Audio files

Extract files from the Anki deck:

```sh
python3 scripts/download_sentence_audio.py --output data/audio --workers 8
```

Upload `data/audio/` to your object storage so the relative key matches `sentence.audio_path`. Keep the same filenames if you can; changing keys requires updating the database. Set `AUDIO_BASE_URL` to the public HTTPS base URL of the bucket or CDN.

Example with rclone:

```sh
rclone copy data/audio remote:jitori-audio --transfers 16
```

The app does not need storage credentials. Both browser playback and AnkiConnect download audio from `AUDIO_BASE_URL`.

Verify audio after moving files by checking that paths from the database answer with HTTP 200 under the new base URL.
