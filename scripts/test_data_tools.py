from __future__ import annotations

import json
import sqlite3
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from import_dictionaries import import_items, parse_jmdict_items, parse_kanjidict_items
from import_d1_export import import_d1_export
from import_wiktionary import import_entries
from sentences_common import build_normalized_sentence_record, extract_audio_filenames, strip_html
from sqlite_store import PROJECT_ROOT, connect_database


class DataToolTests(unittest.TestCase):
	def test_connect_database_creates_schema(self) -> None:
		with tempfile.TemporaryDirectory() as tmp:
			connection = connect_database(Path(tmp) / "jitori.sqlite")
			try:
				tables = {
					row[0]
					for row in connection.execute("SELECT name FROM sqlite_master WHERE type = 'table'")
				}
				self.assertTrue({"sentence", "jmdict_entry", "jmdict_term", "kanjidict_entry", "wiktionary_entry", "wiktionary_term"} <= tables)
			finally:
				connection.close()

	def test_seed_sql_populates_development_database(self) -> None:
		seed_sql = (PROJECT_ROOT / "data" / "seed_dev.sql").read_text(encoding="utf-8")
		with tempfile.TemporaryDirectory() as tmp:
			connection = connect_database(Path(tmp) / "jitori.sqlite")
			try:
				connection.executescript("BEGIN;\n" + seed_sql + "\nCOMMIT;")
				counts = {
					table: connection.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]
					for table in ("sentence", "jmdict_entry", "kanjidict_entry", "wiktionary_entry")
				}
				self.assertEqual(counts, {"sentence": 56, "jmdict_entry": 8, "kanjidict_entry": 11, "wiktionary_entry": 7})
				row = connection.execute("SELECT translation FROM sentence WHERE id = 'dev-eating'").fetchone()
				self.assertIn("Yesterday I ate delicious bread.", row[0])
			finally:
				connection.close()

	def test_wiktionary_import_skips_invalid_and_non_japanese_lines(self) -> None:
		with tempfile.TemporaryDirectory() as tmp:
			source = Path(tmp) / "entries.jsonl"
			entries = [
				{"lang_code": "ja", "word": "食べる", "pos": "verb", "forms": [{"form": "たべる"}], "senses": [{"glosses": ["to eat"]}]},
				{"lang_code": "en", "word": "eat", "senses": [{"glosses": ["consume"]}]},
				{"lang_code": "ja", "word": "", "senses": [{"glosses": ["empty"]}]},
			]
			source.write_text("\n".join(json.dumps(entry, ensure_ascii=False) for entry in entries) + "\nnot json\n", encoding="utf-8")
			connection = connect_database(Path(tmp) / "jitori.sqlite")
			try:
				count = import_entries(source, connection, 2)
				self.assertEqual(count, 1)
				row = connection.execute("SELECT primary_kanji, primary_reading, definition, parts_of_speech FROM wiktionary_entry").fetchone()
				self.assertEqual(row, ("食べる", "たべる", "to eat", "verb"))
				terms = {row[0] for row in connection.execute("SELECT term FROM wiktionary_term")}
				self.assertEqual(terms, {"食べる", "たべる"})
				self.assertEqual(import_entries(source, connection, 2), 1)
				self.assertEqual(connection.execute("SELECT COUNT(*) FROM wiktionary_entry").fetchone()[0], 1)
			finally:
				connection.close()

	def test_yomitan_kanji_import(self) -> None:
		with tempfile.TemporaryDirectory() as tmp:
			archive_path = Path(tmp) / "KANJIDIC_english.zip"
			payload = [["食", "ショク ジキ", "くう たべる", "", ["eat", "food"], {"grade": 2, "jlpt": 4, "strokes": 9, "freq": 328}]]
			with zipfile.ZipFile(archive_path, "w") as archive:
				archive.writestr("kanji_bank_1.json", json.dumps(payload, ensure_ascii=False))
			items = parse_kanjidict_items(archive_path)
			self.assertEqual(len(items), 1)
			connection = connect_database(Path(tmp) / "jitori.sqlite")
			try:
				self.assertEqual(import_items(connection, items), 1)
				row = connection.execute("SELECT literal, grade, jlpt, stroke_count, frequency, on_readings, meanings FROM kanjidict_entry").fetchone()
				self.assertEqual(row, ("食", 2, 4, 9, 328, "ショク; ジキ", "eat; food"))
			finally:
				connection.close()

	def test_d1_export_import_drops_audio_url_and_preserves_rows(self) -> None:
		with tempfile.TemporaryDirectory() as tmp:
			dump_path = Path(tmp) / "d1.sql"
			source = sqlite3.connect(":memory:")
			source.executescript(
				"""
				CREATE TABLE sentence (
					id TEXT PRIMARY KEY, source TEXT NOT NULL, audio_path TEXT NOT NULL, audio_url TEXT NOT NULL,
					sentence TEXT NOT NULL, translation TEXT NOT NULL, word TEXT NOT NULL DEFAULT '',
					word_definition TEXT NOT NULL DEFAULT '', sentence_length INTEGER NOT NULL,
					created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
				);
				CREATE TABLE jmdict_entry (ent_seq INTEGER PRIMARY KEY, primary_kanji TEXT NOT NULL, primary_reading TEXT NOT NULL, gloss TEXT NOT NULL, parts_of_speech TEXT NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
				CREATE TABLE jmdict_term (term TEXT NOT NULL, ent_seq INTEGER NOT NULL, term_kind TEXT NOT NULL, is_primary INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (term, ent_seq, term_kind), FOREIGN KEY (ent_seq) REFERENCES jmdict_entry(ent_seq) ON DELETE CASCADE);
				CREATE TABLE kanjidict_entry (literal TEXT PRIMARY KEY, grade INTEGER, jlpt INTEGER, stroke_count INTEGER, frequency INTEGER, on_readings TEXT NOT NULL, kun_readings TEXT NOT NULL, nanori TEXT NOT NULL, meanings TEXT NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
				CREATE TABLE wiktionary_entry (id INTEGER PRIMARY KEY, primary_kanji TEXT NOT NULL, primary_reading TEXT NOT NULL, definition TEXT NOT NULL, parts_of_speech TEXT NOT NULL, source_url TEXT NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
				CREATE TABLE wiktionary_term (term TEXT NOT NULL, entry_id INTEGER NOT NULL, term_kind TEXT NOT NULL, PRIMARY KEY (term, entry_id, term_kind), FOREIGN KEY (entry_id) REFERENCES wiktionary_entry(id) ON DELETE CASCADE);
				INSERT INTO sentence (id, source, audio_path, audio_url, sentence, translation, sentence_length) VALUES ('1', 'src', 'one.ogg', 'https://old/one.ogg', '猫だ。', 'It is a cat.', 3);
				INSERT INTO jmdict_entry (ent_seq, primary_kanji, primary_reading, gloss, parts_of_speech) VALUES (1, '猫', 'ねこ', '["cat"]', 'noun');
				INSERT INTO jmdict_term (term, ent_seq, term_kind, is_primary) VALUES ('猫', 1, 'kanji', 1);
				INSERT INTO kanjidict_entry (literal, grade, jlpt, stroke_count, frequency, on_readings, kun_readings, nanori, meanings) VALUES ('猫', 8, 2, 11, 1700, '', 'ねこ', '', 'cat');
				INSERT INTO wiktionary_entry (id, primary_kanji, primary_reading, definition, parts_of_speech, source_url) VALUES (1, '猫', 'ねこ', 'ねこ。', '名詞', 'https://example');
				INSERT INTO wiktionary_term (term, entry_id, term_kind) VALUES ('猫', 1, 'headword');
				"""
			)
			dump_path.write_text("\n".join(source.iterdump()), encoding="utf-8")
			source.close()
			database_path = Path(tmp) / "jitori.sqlite"
			counts = import_d1_export(dump_path, database_path)
			self.assertTrue(all(source_count == target_count for source_count, target_count in counts.values()))
			target = sqlite3.connect(str(database_path))
			try:
				columns = {row[1] for row in target.execute("PRAGMA table_info(sentence)")}
				self.assertNotIn("audio_url", columns)
				row = target.execute("SELECT id, audio_path, sentence FROM sentence").fetchone()
				self.assertEqual(row, ("1", "one.ogg", "猫だ。"))
				self.assertEqual(target.execute("SELECT COUNT(*) FROM sentence").fetchone()[0], 1)
			finally:
				target.close()

	def test_yomitan_jmdict_import(self) -> None:
		with tempfile.TemporaryDirectory() as tmp:
			archive_path = Path(tmp) / "JMdict_english.zip"
			payload = [
				["食べる", "たべる", "", "", "", ["to eat", "to live on"], 1358280, "v1 ichidan"],
				["食べる", "たべる", "", "", "", ["to subsist on"], 1358280, "v1"],
			]
			with zipfile.ZipFile(archive_path, "w") as archive:
				archive.writestr("term_bank_1.json", json.dumps(payload, ensure_ascii=False))
			items = parse_jmdict_items(archive_path)
			self.assertEqual(len(items), 1)
			connection = connect_database(Path(tmp) / "jitori.sqlite")
			try:
				self.assertEqual(import_items(connection, items), 1)
				row = connection.execute("SELECT ent_seq, primary_kanji, primary_reading, parts_of_speech FROM jmdict_entry").fetchone()
				self.assertEqual(row, (1358280, "食べる", "たべる", "v1; ichidan"))
				terms = {(row[0], row[1], row[2]) for row in connection.execute("SELECT term, term_kind, is_primary FROM jmdict_term")}
				self.assertEqual(terms, {("食べる", "kanji", 1), ("たべる", "reading", 1)})
			finally:
				connection.close()

	def test_sentence_normalization(self) -> None:
		record = build_normalized_sentence_record(
			note_id="123",
			source="sample",
			audio_path="/audio/one.ogg",
			sentence=" 猫だ。 ",
			translation=" It is a cat. ",
		)
		self.assertEqual(record["audio_path"], "audio/one.ogg")
		self.assertEqual(record["sentence"], "猫だ。")
		self.assertEqual(record["translation"], "It is a cat.")
		self.assertNotIn("audio_url", record)
		self.assertEqual(extract_audio_filenames("hello [sound:one.ogg] [sound:two.ogg]"), ["one.ogg", "two.ogg"])
		self.assertEqual(strip_html("line one<br>line two <b>bold</b>"), "line one\nline two bold")


if __name__ == "__main__":
	unittest.main()
