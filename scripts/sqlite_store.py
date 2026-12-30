from __future__ import annotations

import sqlite3
from pathlib import Path

PROJECT_ROOT = Path(__file__).resolve().parent.parent
MIGRATION_PATH = PROJECT_ROOT / "migrations" / "0001_init.sql"
DEFAULT_DATABASE_PATH = PROJECT_ROOT / "jitori.sqlite"


def table_exists(connection: sqlite3.Connection, name: str) -> bool:
	row = connection.execute(
		"SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ? LIMIT 1",
		(name,)
	).fetchone()
	return row is not None


def connect_database(path: Path, ensure_schema: bool = True) -> sqlite3.Connection:
	database_path = Path(path)
	database_path.parent.mkdir(parents=True, exist_ok=True)
	connection = sqlite3.connect(str(database_path))
	connection.execute("PRAGMA foreign_keys = ON")
	if ensure_schema and not table_exists(connection, "sentence"):
		connection.executescript(MIGRATION_PATH.read_text(encoding="utf-8"))
		connection.commit()
	return connection
