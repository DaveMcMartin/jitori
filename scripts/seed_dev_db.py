from __future__ import annotations

import argparse
from pathlib import Path

from sqlite_store import DEFAULT_DATABASE_PATH, PROJECT_ROOT, connect_database

SEED_PATH = PROJECT_ROOT / "data" / "seed_dev.sql"


def parse_args() -> argparse.Namespace:
	parser = argparse.ArgumentParser(description="Create or reseed a local SQLite database with sample data.")
	parser.add_argument("--db", type=Path, default=DEFAULT_DATABASE_PATH)
	parser.add_argument("--reset", action="store_true", help="Delete the existing database file first")
	return parser.parse_args()


def main() -> int:
	args = parse_args()
	if args.reset:
		for suffix in ("", "-wal", "-shm"):
			path = Path(f"{args.db}{suffix}")
			if path.exists():
				path.unlink()
	connection = connect_database(args.db)
	try:
		connection.executescript("BEGIN;\n" + SEED_PATH.read_text(encoding="utf-8") + "\nCOMMIT;")
		counts = {
			table: connection.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]
			for table in ("sentence", "jmdict_entry", "kanjidict_entry", "wiktionary_entry")
		}
	finally:
		connection.close()
	print(
		f"Seeded {args.db}: {counts['sentence']} sentences, {counts['jmdict_entry']} JMdict entries, "
		f"{counts['kanjidict_entry']} kanji, {counts['wiktionary_entry']} Wiktionary entries."
	)
	return 0


if __name__ == "__main__":
	raise SystemExit(main())
