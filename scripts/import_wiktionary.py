from __future__ import annotations

import argparse
import gzip
import json
from collections.abc import Iterable
from pathlib import Path
from typing import Iterator
from urllib.parse import quote

from sqlite_store import DEFAULT_DATABASE_PATH, connect_database


def unique(values: Iterable[str]) -> list[str]:
	seen: set[str] = set()
	result: list[str] = []
	for value in values:
		normalized = value.strip()
		if normalized and normalized not in seen:
			seen.add(normalized)
			result.append(normalized)
	return result


def japanese_text(value: object) -> str:
	if isinstance(value, str):
		return value.strip()
	if isinstance(value, list):
		return ' '.join(filter(None, (japanese_text(item) for item in value))).strip()
	return ''


def reading_candidates(entry: dict[str, object]) -> list[str]:
	forms = entry.get('forms', [])
	if not isinstance(forms, list):
		return []
	values = [
		form.get('form', '')
		for form in forms
		if isinstance(form, dict) and isinstance(form.get('form'), str)
	]
	return unique(value for value in values if any('\u3040' <= char <= '\u30ff' for char in value))


def sense_definitions(entry: dict[str, object]) -> list[str]:
	senses = entry.get('senses', [])
	if not isinstance(senses, list):
		return []
	definitions: list[str] = []
	for sense in senses:
		if not isinstance(sense, dict):
			continue
		glosses = sense.get('glosses', sense.get('raw_glosses', []))
		if isinstance(glosses, list):
			definitions.extend(japanese_text(gloss) for gloss in glosses)
		elif isinstance(glosses, str):
			definitions.append(japanese_text(glosses))
	return unique(definitions)


def entry_terms(entry: dict[str, object], headword: str, readings: list[str]) -> list[tuple[str, str]]:
	terms = [(headword, 'headword')]
	terms.extend((reading, 'reading') for reading in readings)
	forms = entry.get('forms', [])
	if isinstance(forms, list):
		terms.extend(
			(form['form'], 'form')
			for form in forms
			if isinstance(form, dict) and isinstance(form.get('form'), str) and form['form'].strip()
		)
	seen: set[tuple[str, str]] = set()
	return [term for term in terms if not (term in seen or seen.add(term))]


def source_lines(path: Path) -> Iterator[str]:
	open_file = gzip.open if path.suffix == '.gz' else open
	with open_file(path, 'rt', encoding='utf-8') as source:
		for line in source:
			yield line


def import_entries(source_path: Path, connection, batch_size: int) -> int:
	connection.execute("DELETE FROM wiktionary_entry")
	batch: list[tuple] = []
	entry_id = 0
	flush_size = max(1, batch_size)

	def flush() -> None:
		if not batch:
			return
		connection.executemany(
			"INSERT OR REPLACE INTO wiktionary_entry (id, primary_kanji, primary_reading, definition, parts_of_speech, source_url) VALUES (?, ?, ?, ?, ?, ?)",
			[(row[0], row[1], row[2], row[3], row[4], row[5]) for row in batch]
		)
		term_rows = [(term, row[0], kind) for row in batch for term, kind in row[6]]
		connection.executemany(
			"INSERT OR REPLACE INTO wiktionary_term (term, entry_id, term_kind) VALUES (?, ?, ?)",
			term_rows
		)
		batch.clear()

	with connection:
		for line in source_lines(source_path):
			try:
				entry = json.loads(line)
			except json.JSONDecodeError:
				continue
			if not isinstance(entry, dict) or entry.get('lang_code') != 'ja':
				continue
			headword = japanese_text(entry.get('word'))
			definitions = sense_definitions(entry)
			if not headword or not definitions:
				continue
			entry_id += 1
			readings = reading_candidates(entry)
			reading = readings[0] if readings else headword
			part_of_speech = japanese_text(entry.get('pos')) or 'unknown'
			url = f'https://ja.wiktionary.org/wiki/{quote(headword)}'
			batch.append((
				entry_id,
				headword,
				reading,
				'; '.join(definitions),
				part_of_speech,
				url,
				entry_terms(entry, headword, readings)
			))
			if len(batch) >= flush_size:
				flush()
		flush()
	return entry_id


def parse_args() -> argparse.Namespace:
	parser = argparse.ArgumentParser(description='Import a Kaikki Japanese Wiktionary JSONL export into SQLite.')
	parser.add_argument('source', type=Path)
	parser.add_argument('--db', type=Path, default=DEFAULT_DATABASE_PATH)
	parser.add_argument('--batch-size', type=int, default=5000)
	return parser.parse_args()


def main() -> int:
	args = parse_args()
	if args.batch_size < 1:
		raise SystemExit('--batch-size must be at least 1.')
	if not args.source.is_file():
		raise SystemExit(f'Source file not found: {args.source}')
	connection = connect_database(args.db)
	try:
		count = import_entries(args.source, connection, args.batch_size)
	finally:
		connection.close()
	print(f'Imported {count} Wiktionary entries into {args.db}.')
	return 0


if __name__ == '__main__':
	raise SystemExit(main())
