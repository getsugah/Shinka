CREATE TABLE notes (
  id TEXT PRIMARY KEY, content TEXT NOT NULL, category TEXT NOT NULL,
  source TEXT NOT NULL, topic TEXT NOT NULL, digest TEXT NOT NULL UNIQUE,
  status TEXT NOT NULL, confidence REAL NOT NULL, importance REAL NOT NULL,
  created INTEGER NOT NULL, modified INTEGER NOT NULL, used INTEGER
);
CREATE INDEX notes_topic ON notes(topic,status);
CREATE VIRTUAL TABLE words USING fts5(content,tokenize='unicode61 remove_diacritics 2');
CREATE TRIGGER note_insert AFTER INSERT ON notes BEGIN
  INSERT INTO words(rowid,content) VALUES(new.rowid,new.content);
END;
CREATE TRIGGER note_update AFTER UPDATE OF content ON notes BEGIN
  UPDATE words SET content=new.content WHERE rowid=new.rowid;
END;
CREATE TRIGGER note_delete AFTER DELETE ON notes BEGIN
  DELETE FROM words WHERE rowid=old.rowid;
END;
CREATE TABLE forgotten(digest TEXT PRIMARY KEY);
-- Journal incrémental sans copie du contenu. Un futur consommateur valide
-- ses modifications et son curseur dans la même transaction.
CREATE TABLE events(seq INTEGER PRIMARY KEY AUTOINCREMENT, note TEXT NOT NULL, kind TEXT NOT NULL);
CREATE TABLE cursors(consumer TEXT PRIMARY KEY, seq INTEGER NOT NULL);
PRAGMA user_version=1;
