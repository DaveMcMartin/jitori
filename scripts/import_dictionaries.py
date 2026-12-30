from __future__ import annotations

import argparse
import json
import sys
import xml.etree.ElementTree as ET
import zipfile
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Iterable, Literal

from sqlite_store import DEFAULT_DATABASE_PATH, connect_database


@dataclass(frozen=True)
class JMDictImportItem:
	item_id: str
	ent_seq: int
	primary_kanji: str
	primary_reading: str
	gloss: str
	parts_of_speech: list[str]
	terms_kanji: list[str]
	terms_reading: list[str]


@dataclass(frozen=True)
class KanjidictImportItem:
	item_id: str
	literal: str
	grade: int | None
	jlpt: int | None
	stroke_count: int | None
	frequency: int | None
	on_readings: list[str]
	kun_readings: list[str]
	nanori: list[str]
	meanings: list[str]


ImportItem = JMDictImportItem | KanjidictImportItem


def unique(items: Iterable[Any]) -> list[Any]:
	seen: set[Any] = set()
	result: list[Any] = []
	for item in items:
		if not item:
			continue
		key = str(item) if isinstance(item, (list, dict)) else item
		if key not in seen:
			seen.add(key)
			result.append(item)
	return result


def stringify_gloss(gloss: Any) -> str:
	if isinstance(gloss, str):
		return gloss
	if isinstance(gloss, list):
		return " ".join(stringify_gloss(item) for item in gloss if item)
	if isinstance(gloss, dict):
		text = gloss.get("text")
		if text is not None:
			return stringify_gloss(text)
		content = gloss.get("content")
		if content is not None:
			return stringify_gloss(content)
		return ""
	return str(gloss)


def parse_int(value: str | None) -> int | None:
	if value is None:
		return None
	try:
		text = str(value).strip()
		if not text:
			return None
		return int(text)
	except ValueError:
		return None


def read_zip_member(zip_path: Path, preferred_tokens: tuple[str, ...], extension: str) -> tuple[zipfile.ZipFile, str]:
	archive = zipfile.ZipFile(zip_path, "r")
	member_names = archive.namelist()
	for token in preferred_tokens:
		for name in member_names:
			if token.lower() in name.lower() and name.lower().endswith(extension):
				return archive, name
	for name in member_names:
		if name.lower().endswith(extension):
			return archive, name
	archive.close()
	raise RuntimeError(f"No {extension} file found in archive: {zip_path}")


def parse_jmdict_items(zip_path: Path) -> list[JMDictImportItem]:
	try:
		archive, member_name = read_zip_member(zip_path, ("jmdict", "jmdict_e"), ".xml")
		return parse_jmdict_xml(archive, member_name)
	except RuntimeError:
		return parse_jmdict_yomitan(zip_path)


def parse_jmdict_xml(archive: zipfile.ZipFile, member_name: str) -> list[JMDictImportItem]:
	try:
		with archive.open(member_name) as handle:
			items: list[JMDictImportItem] = []
			for event, elem in ET.iterparse(handle, events=("end",)):
				if event != "end" or elem.tag != "entry":
					continue
				ent_seq_text = elem.findtext("ent_seq", default="0")
				ent_seq = parse_int(ent_seq_text)
				if not ent_seq:
					elem.clear()
					continue
				terms_kanji = unique((value.text or "").strip() for value in elem.findall("k_ele/keb"))
				terms_reading = unique((value.text or "").strip() for value in elem.findall("r_ele/reb"))
				sense_nodes = elem.findall("sense")
				glosses: list[str] = []
				parts_of_speech: list[str] = []
				for sense in sense_nodes:
					for pos in sense.findall("pos"):
						text = (pos.text or "").strip()
						if text:
							parts_of_speech.append(text)
					for gloss in sense.findall("gloss"):
						lang = gloss.attrib.get("{http://www.w3.org/XML/1998/namespace}lang", "").strip().lower()
						if lang and lang != "eng":
							continue
						text = (gloss.text or "").strip()
						if text:
							glosses.append(text)
				primary_kanji = terms_kanji[0] if terms_kanji else (terms_reading[0] if terms_reading else "")
				primary_reading = terms_reading[0] if terms_reading else primary_kanji
				item = JMDictImportItem(
					item_id=f"jmdict:{ent_seq}",
					ent_seq=ent_seq,
					primary_kanji=primary_kanji,
					primary_reading=primary_reading,
					gloss=json.dumps(unique(glosses)),
					parts_of_speech=unique(parts_of_speech),
					terms_kanji=terms_kanji,
					terms_reading=terms_reading
				)
				items.append(item)
				elem.clear()
			return items
	finally:
		archive.close()


def parse_jmdict_yomitan(zip_path: Path) -> list[JMDictImportItem]:
	print(f"Parsing JMdict from Yomitan format: {zip_path}", file=sys.stderr)
	items_by_seq: dict[int, dict[str, Any]] = {}
	
	with zipfile.ZipFile(zip_path, "r") as archive:
		for name in archive.namelist():
			if not (name.startswith("term_bank_") and name.endswith(".json")):
				continue
			
			with archive.open(name) as handle:
				data = json.load(handle)
				for entry in data:
					if len(entry) < 8:
						continue
					
					kanji = entry[0]
					reading = entry[1]
					glosses = entry[5]
					ent_seq = entry[6]
					tags = entry[7].split() if isinstance(entry[7], str) else []
					
					if not isinstance(ent_seq, int) or ent_seq <= 0:
						continue
						
					if ent_seq not in items_by_seq:
						items_by_seq[ent_seq] = {
							"ent_seq": ent_seq,
							"kanji": [],
							"reading": [],
							"glosses": [],
							"pos": []
						}
					
					d = items_by_seq[ent_seq]
					if kanji: d["kanji"].append(kanji)
					if reading: d["reading"].append(reading)
					d["glosses"].extend(glosses)
					d["pos"].extend(tags)

	result: list[JMDictImportItem] = []
	for seq, d in items_by_seq.items():
		terms_kanji = unique(d["kanji"])
		terms_reading = unique(d["reading"])
		primary_kanji = terms_kanji[0] if terms_kanji else (terms_reading[0] if terms_reading else "")
		primary_reading = terms_reading[0] if terms_reading else primary_kanji
		
		item = JMDictImportItem(
			item_id=f"jmdict:{seq}",
			ent_seq=seq,
			primary_kanji=primary_kanji,
			primary_reading=primary_reading,
			gloss=json.dumps(d["glosses"]),
			parts_of_speech=unique(d["pos"]),
			terms_kanji=terms_kanji,
			terms_reading=terms_reading
		)
		result.append(item)
	return result


def parse_kanjidict_items(zip_path: Path) -> list[KanjidictImportItem]:
	try:
		archive, member_name = read_zip_member(zip_path, ("kanjidic", "kanjidict2"), ".xml")
		return parse_kanjidict_xml(archive, member_name)
	except RuntimeError:
		return parse_kanjidict_yomitan(zip_path)


def parse_kanjidict_xml(archive: zipfile.ZipFile, member_name: str) -> list[KanjidictImportItem]:
	try:
		with archive.open(member_name) as handle:
			items: list[KanjidictImportItem] = []
			for event, elem in ET.iterparse(handle, events=("end",)):
				if event != "end" or elem.tag != "character":
					continue
				literal = (elem.findtext("literal") or "").strip()
				if not literal:
					elem.clear()
					continue
				on_readings: list[str] = []
				kun_readings: list[str] = []
				meanings: list[str] = []
				for reading in elem.findall("reading_meaning/rmgroup/reading"):
					value = (reading.text or "").strip()
					r_type = (reading.attrib.get("r_type") or "").strip()
					if not value:
						continue
					if r_type == "ja_on":
						on_readings.append(value)
					elif r_type == "ja_kun":
						kun_readings.append(value)
				for meaning in elem.findall("reading_meaning/rmgroup/meaning"):
					lang = (meaning.attrib.get("m_lang") or "").strip().lower()
					if lang and lang != "en":
						continue
					value = (meaning.text or "").strip()
					if value:
						meanings.append(value)
				nanori = unique((node.text or "").strip() for node in elem.findall("reading_meaning/nanori"))
				item = KanjidictImportItem(
					item_id=f"kanji:{literal}",
					literal=literal,
					grade=parse_int(elem.findtext("misc/grade")),
					jlpt=parse_int(elem.findtext("misc/jlpt")),
					stroke_count=parse_int(elem.findtext("misc/stroke_count")),
					frequency=parse_int(elem.findtext("misc/freq")),
					on_readings=unique(on_readings),
					kun_readings=unique(kun_readings),
					nanori=nanori,
					meanings=unique(meanings)
				)
				items.append(item)
				elem.clear()
			return items
	finally:
		archive.close()


def parse_kanjidict_yomitan(zip_path: Path) -> list[KanjidictImportItem]:
	print(f"Parsing KANJIDICT from Yomitan format: {zip_path}", file=sys.stderr)
	items: list[KanjidictImportItem] = []
	with zipfile.ZipFile(zip_path, "r") as archive:
		for name in archive.namelist():
			if not (name.startswith("kanji_bank_") and name.endswith(".json")):
				continue
			
			with archive.open(name) as handle:
				data = json.load(handle)
				for entry in data:
					if len(entry) < 6:
						continue
					
					literal = entry[0]
					on_readings = entry[1].split() if entry[1] else []
					kun_readings = entry[2].split() if entry[2] else []
					meanings = entry[4]
					stats = entry[5] if isinstance(entry[5], dict) else {}
					
					item = KanjidictImportItem(
						item_id=f"kanji:{literal}",
						literal=literal,
						grade=parse_int(stats.get("grade")),
						jlpt=parse_int(stats.get("jlpt")),
						stroke_count=parse_int(stats.get("strokes")),
						frequency=parse_int(stats.get("freq")),
						on_readings=unique(on_readings),
						kun_readings=unique(kun_readings),
						nanori=[],
						meanings=unique(meanings)
					)
					items.append(item)
	return items


def join_list(values: list[str]) -> str:
	return "; ".join(value for value in values if value)


def import_items(connection, items: list[ImportItem]) -> int:
	count = 0
	with connection:
		for item in items:
			if isinstance(item, JMDictImportItem):
				connection.execute(
					"INSERT OR REPLACE INTO jmdict_entry (ent_seq, primary_kanji, primary_reading, gloss, parts_of_speech) VALUES (?, ?, ?, ?, ?)",
					(item.ent_seq, item.primary_kanji, item.primary_reading, item.gloss, join_list(item.parts_of_speech))
				)
				connection.execute("DELETE FROM jmdict_term WHERE ent_seq = ?", (item.ent_seq,))
				term_rows = [
					(term, item.ent_seq, "kanji", 1 if index == 0 else 0)
					for index, term in enumerate(item.terms_kanji)
				] + [
					(term, item.ent_seq, "reading", 1 if index == 0 else 0)
					for index, term in enumerate(item.terms_reading)
				]
				connection.executemany(
					"INSERT OR REPLACE INTO jmdict_term (term, ent_seq, term_kind, is_primary) VALUES (?, ?, ?, ?)",
					term_rows
				)
			else:
				connection.execute(
					"INSERT OR REPLACE INTO kanjidict_entry (literal, grade, jlpt, stroke_count, frequency, on_readings, kun_readings, nanori, meanings) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
					(
						item.literal,
						item.grade,
						item.jlpt,
						item.stroke_count,
						item.frequency,
						join_list(item.on_readings),
						join_list(item.kun_readings),
						join_list(item.nanori),
						join_list(item.meanings)
					)
				)
			count += 1
	return count


def parse_args() -> argparse.Namespace:
	parser = argparse.ArgumentParser(description="Import JMdict and KANJIDICT into SQLite.")
	parser.add_argument("--jmdict-zip", type=Path, default=Path("JMdict_english.zip"))
	parser.add_argument("--kanjidict-zip", type=Path, default=Path("KANJIDIC_english.zip"))
	parser.add_argument("--db", type=Path, default=DEFAULT_DATABASE_PATH)
	parser.add_argument("--scope", choices=("all", "jmdict", "kanjidict"), default="all")
	return parser.parse_args()


def resolve_input(path: Path) -> Path:
	if path.exists():
		return path
	root_path = Path(__file__).resolve().parent.parent / path.name
	return root_path if root_path.exists() else path


def main() -> int:
	args = parse_args()
	args.jmdict_zip = resolve_input(args.jmdict_zip)
	args.kanjidict_zip = resolve_input(args.kanjidict_zip)
	if args.scope in {"all", "jmdict"} and not args.jmdict_zip.exists():
		raise SystemExit(f"JMdict source not found: {args.jmdict_zip}")
	if args.scope in {"all", "kanjidict"} and not args.kanjidict_zip.exists():
		raise SystemExit(f"KANJIDICT source not found: {args.kanjidict_zip}")

	all_items: list[ImportItem] = []
	if args.scope in {"all", "jmdict"}:
		print("Parsing JMdict...", file=sys.stderr)
		all_items.extend(parse_jmdict_items(args.jmdict_zip))
	if args.scope in {"all", "kanjidict"}:
		print("Parsing KANJIDICT...", file=sys.stderr)
		all_items.extend(parse_kanjidict_items(args.kanjidict_zip))
	if not all_items:
		print("No items found to import.", file=sys.stderr)
		return 1

	connection = connect_database(args.db)
	try:
		count = import_items(connection, all_items)
	finally:
		connection.close()
	print(f"Imported {count} dictionary entries into {args.db}.", file=sys.stderr)
	return 0


if __name__ == "__main__":
	raise SystemExit(main())
