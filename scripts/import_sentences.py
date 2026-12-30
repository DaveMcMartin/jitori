from __future__ import annotations

import argparse
from pathlib import Path

from sentences_common import default_sentence_input_path, iter_normalized_sentences, validate_sentence_input_path
from sqlite_store import DEFAULT_DATABASE_PATH, connect_database


def parse_args() -> argparse.Namespace:
	parser = argparse.ArgumentParser(description="Import sentence records into SQLite.")
	parser.add_argument("--input", type=Path, default=default_sentence_input_path())
	parser.add_argument("--db", type=Path, default=DEFAULT_DATABASE_PATH)
	parser.add_argument("--batch-size", type=int, default=5000)
	return parser.parse_args()


def import_sentences(input_path: Path, connection, batch_size: int) -> int:
	connection.execute("DELETE FROM sentence")
	batch: list[tuple] = []
	count = 0

	def flush() -> None:
		if batch:
			connection.executemany(
				"""
				INSERT OR REPLACE INTO sentence (
					id, source, audio_path, sentence, translation, word, word_definition, sentence_length
				) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
				""",
				batch
			)
			batch.clear()

	with connection:
		for record in iter_normalized_sentences(input_path):
			sentence = record["sentence"]
			batch.append((
				record["id"],
				record["source"],
				record["audio_path"],
				sentence,
				record["translation"],
				record["word"],
				record["word_definition"],
				len(sentence)
			))
			count += 1
			if len(batch) >= batch_size:
				flush()
		flush()
	return count


def main() -> int:
	args = parse_args()
	input_path = validate_sentence_input_path(args.input)
	if args.batch_size < 1:
		raise SystemExit("--batch-size must be at least 1.")
	connection = connect_database(args.db)
	try:
		count = import_sentences(input_path, connection, args.batch_size)
	finally:
		connection.close()
	print(f"Imported {count} sentences into {args.db}.")
	return 0


if __name__ == "__main__":
	raise SystemExit(main())
