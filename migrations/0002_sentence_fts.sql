DROP INDEX IF EXISTS idx_sentence_sentence;
DROP INDEX IF EXISTS idx_sentence_word;
DROP INDEX IF EXISTS idx_sentence_length;
CREATE INDEX idx_sentence_length_sentence ON sentence(sentence_length, sentence);

CREATE VIRTUAL TABLE sentence_fts USING fts5(
	sentence,
	word,
	translation,
	content='sentence',
	tokenize='trigram'
);

CREATE TRIGGER sentence_fts_ai AFTER INSERT ON sentence BEGIN
	INSERT INTO sentence_fts(rowid, sentence, word, translation)
	VALUES (new.rowid, new.sentence, new.word, new.translation);
END;

CREATE TRIGGER sentence_fts_ad AFTER DELETE ON sentence BEGIN
	INSERT INTO sentence_fts(sentence_fts, rowid, sentence, word, translation)
	VALUES ('delete', old.rowid, old.sentence, old.word, old.translation);
END;

CREATE TRIGGER sentence_fts_au AFTER UPDATE ON sentence BEGIN
	INSERT INTO sentence_fts(sentence_fts, rowid, sentence, word, translation)
	VALUES ('delete', old.rowid, old.sentence, old.word, old.translation);
	INSERT INTO sentence_fts(rowid, sentence, word, translation)
	VALUES (new.rowid, new.sentence, new.word, new.translation);
END;

INSERT INTO sentence_fts(sentence_fts) VALUES ('rebuild');
