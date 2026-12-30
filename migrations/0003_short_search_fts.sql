DROP TRIGGER IF EXISTS sentence_fts_ai;
DROP TRIGGER IF EXISTS sentence_fts_ad;
DROP TRIGGER IF EXISTS sentence_fts_au;
DROP TABLE IF EXISTS sentence_fts;

CREATE VIRTUAL TABLE sentence_fts USING fts5(
	content,
	content='',
	contentless_delete=1,
	tokenize='trigram'
);

CREATE TRIGGER sentence_fts_ai AFTER INSERT ON sentence BEGIN
	INSERT INTO sentence_fts(rowid, content)
	WITH RECURSIVE chars(pos) AS (
		SELECT 1
		UNION ALL
		SELECT pos + 1 FROM chars
		WHERE pos < length(new.sentence || char(30) || new.word || char(30) || new.translation)
	),
	tokens(body) AS (
		SELECT group_concat(ch, '|')
		FROM (
			SELECT substr(new.sentence || char(30) || new.word || char(30) || new.translation, pos, 1) AS ch
			FROM chars
			ORDER BY pos
		)
	)
	SELECT new.rowid, '|' || body || '|' FROM tokens;
END;

CREATE TRIGGER sentence_fts_ad AFTER DELETE ON sentence BEGIN
	DELETE FROM sentence_fts WHERE rowid = old.rowid;
END;

CREATE TRIGGER sentence_fts_au AFTER UPDATE OF sentence, word, translation ON sentence BEGIN
	DELETE FROM sentence_fts WHERE rowid = old.rowid;
	INSERT INTO sentence_fts(rowid, content)
	WITH RECURSIVE chars(pos) AS (
		SELECT 1
		UNION ALL
		SELECT pos + 1 FROM chars
		WHERE pos < length(new.sentence || char(30) || new.word || char(30) || new.translation)
	),
	tokens(body) AS (
		SELECT group_concat(ch, '|')
		FROM (
			SELECT substr(new.sentence || char(30) || new.word || char(30) || new.translation, pos, 1) AS ch
			FROM chars
			ORDER BY pos
		)
	)
	SELECT new.rowid, '|' || body || '|' FROM tokens;
END;

INSERT INTO sentence_fts(rowid, content)
SELECT
	s.rowid,
	'|' || (
		WITH RECURSIVE chars(pos) AS (
			SELECT 1
			UNION ALL
			SELECT pos + 1 FROM chars
			WHERE pos < length(s.sentence || char(30) || s.word || char(30) || s.translation)
		)
		SELECT group_concat(ch, '|')
		FROM (
			SELECT substr(s.sentence || char(30) || s.word || char(30) || s.translation, pos, 1) AS ch
			FROM chars
			ORDER BY pos
		)
	) || '|'
FROM sentence s;
