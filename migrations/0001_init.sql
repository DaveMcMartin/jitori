CREATE TABLE sentence (
	id TEXT PRIMARY KEY,
	source TEXT NOT NULL,
	audio_path TEXT NOT NULL,
	sentence TEXT NOT NULL,
	translation TEXT NOT NULL,
	word TEXT NOT NULL DEFAULT '',
	word_definition TEXT NOT NULL DEFAULT '',
	sentence_length INTEGER NOT NULL,
	created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX idx_sentence_audio_path ON sentence(audio_path);
CREATE INDEX idx_sentence_source ON sentence(source);
CREATE INDEX idx_sentence_length ON sentence(sentence_length);
CREATE INDEX idx_sentence_sentence ON sentence(sentence);
CREATE INDEX idx_sentence_word ON sentence(word);

CREATE TABLE jmdict_entry (
	ent_seq INTEGER PRIMARY KEY,
	primary_kanji TEXT NOT NULL,
	primary_reading TEXT NOT NULL,
	gloss TEXT NOT NULL,
	parts_of_speech TEXT NOT NULL,
	created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE jmdict_term (
	term TEXT NOT NULL,
	ent_seq INTEGER NOT NULL,
	term_kind TEXT NOT NULL,
	is_primary INTEGER NOT NULL DEFAULT 0,
	PRIMARY KEY (term, ent_seq, term_kind),
	FOREIGN KEY (ent_seq) REFERENCES jmdict_entry(ent_seq) ON DELETE CASCADE
);

CREATE INDEX idx_jmdict_entry_primary_kanji ON jmdict_entry(primary_kanji);
CREATE INDEX idx_jmdict_entry_primary_reading ON jmdict_entry(primary_reading);
CREATE INDEX idx_jmdict_term_term ON jmdict_term(term);
CREATE INDEX idx_jmdict_term_ent_seq ON jmdict_term(ent_seq);
CREATE INDEX idx_jmdict_term_lookup ON jmdict_term(term, term_kind);

CREATE TABLE kanjidict_entry (
	literal TEXT PRIMARY KEY,
	grade INTEGER,
	jlpt INTEGER,
	stroke_count INTEGER,
	frequency INTEGER,
	on_readings TEXT NOT NULL,
	kun_readings TEXT NOT NULL,
	nanori TEXT NOT NULL,
	meanings TEXT NOT NULL,
	created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX idx_kanjidict_jlpt ON kanjidict_entry(jlpt);
CREATE INDEX idx_kanjidict_grade ON kanjidict_entry(grade);
CREATE INDEX idx_kanjidict_frequency ON kanjidict_entry(frequency);

CREATE TABLE wiktionary_entry (
	id INTEGER PRIMARY KEY,
	primary_kanji TEXT NOT NULL,
	primary_reading TEXT NOT NULL,
	definition TEXT NOT NULL,
	parts_of_speech TEXT NOT NULL,
	source_url TEXT NOT NULL,
	created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE wiktionary_term (
	term TEXT NOT NULL,
	entry_id INTEGER NOT NULL,
	term_kind TEXT NOT NULL,
	PRIMARY KEY (term, entry_id, term_kind),
	FOREIGN KEY (entry_id) REFERENCES wiktionary_entry(id) ON DELETE CASCADE
);

CREATE INDEX idx_wiktionary_entry_primary_kanji ON wiktionary_entry(primary_kanji);
CREATE INDEX idx_wiktionary_entry_primary_reading ON wiktionary_entry(primary_reading);
CREATE INDEX idx_wiktionary_term_term ON wiktionary_term(term);
CREATE INDEX idx_wiktionary_term_entry_id ON wiktionary_term(entry_id);
