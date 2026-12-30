DELETE FROM sentence_fts;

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
