from __future__ import annotations

import argparse
import sqlite3
import tempfile
from pathlib import Path

from sqlite_store import DEFAULT_DATABASE_PATH, connect_database

TABLE_COLUMNS = {
	"sentence": ["id", "source", "audio_path", "sentence", "translation", "word", "word_definition", "sentence_length", "created_at"],
	"jmdict_entry": ["ent_seq", "primary_kanji", "primary_reading", "gloss", "parts_of_speech", "created_at"],
	"jmdict_term": ["term", "ent_seq", "term_kind", "is_primary"],
	"kanjidict_entry": ["literal", "grade", "jlpt", "stroke_count", "frequency", "on_readings", "kun_readings", "nanori", "meanings", "created_at"],
	"wiktionary_entry": ["id", "primary_kanji", "primary_reading", "definition", "parts_of_speech", "source_url", "created_at"],
	"wiktionary_term": ["term", "entry_id", "term_kind"],
}

COPY_ORDER = ["sentence", "jmdict_entry", "jmdict_term", "kanjidict_entry", "wiktionary_entry", "wiktionary_term"]
DELETE_ORDER = list(reversed(COPY_ORDER))


def table_columns(connection: sqlite3.Connection, schema: str, table: str) -> set[str]:
	return {row[1] for row in connection.execute(f"PRAGMA {schema}.table_info({table})")}


def import_d1_export(dump_path: Path, database_path: Path) -> dict[str, tuple[int, int]]:
	with tempfile.TemporaryDirectory() as tmp:
		source_path = Path(tmp) / "d1-export.sqlite"
		source = sqlite3.connect(str(source_path))
		try:
			source.execute("PRAGMA journal_mode=OFF")
			source.execute("PRAGMA synchronous=OFF")
			dump = dump_path.read_text(encoding="utf-8")
			script = dump if "BEGIN TRANSACTION;" in dump else "BEGIN;\n" + dump + "\nCOMMIT;"
			source.executescript(script)
		finally:
			source.close()

		target = connect_database(database_path)
		try:
			target.execute("ATTACH DATABASE ? AS source_db", (str(source_path),))
			source_counts = {
				table: target.execute(f"SELECT COUNT(*) FROM source_db.{table}").fetchone()[0]
				for table in COPY_ORDER
			}
			with target:
				for table in DELETE_ORDER:
					target.execute(f"DELETE FROM main.{table}")
				for table in COPY_ORDER:
					expected = set(TABLE_COLUMNS[table])
					actual = table_columns(target, "source_db", table)
					missing = expected - actual
					if missing:
						raise RuntimeError(f"Source table {table} is missing columns: {', '.join(sorted(missing))}")
					columns = ", ".join(TABLE_COLUMNS[table])
					target.execute(f"INSERT INTO main.{table} ({columns}) SELECT {columns} FROM source_db.{table}")
			target_counts = {
				table: target.execute(f"SELECT COUNT(*) FROM main.{table}").fetchone()[0]
				for table in COPY_ORDER
			}
			target.execute("DETACH DATABASE source_db")
			return {table: (source_counts[table], target_counts[table]) for table in COPY_ORDER}
		finally:
			target.close()


def parse_args() -> argparse.Namespace:
	parser = argparse.ArgumentParser(description="Copy a Wrangler D1 SQL export into the new SQLite schema.")
	parser.add_argument("dump", type=Path)
	parser.add_argument("--db", type=Path, default=DEFAULT_DATABASE_PATH)
	return parser.parse_args()


def main() -> int:
	args = parse_args()
	if not args.dump.is_file():
		raise SystemExit(f"D1 export not found: {args.dump}")
	counts = import_d1_export(args.dump, args.db)
	for table, (source_count, target_count) in counts.items():
		print(f"{table}: source={source_count} imported={target_count}")
		if source_count != target_count:
			raise SystemExit(f"Row count mismatch for {table}")
	print(f"Imported D1 export into {args.db}.")
	return 0


if __name__ == "__main__":
	raise SystemExit(main())
