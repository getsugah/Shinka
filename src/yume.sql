CREATE TABLE yume_cycles(
 id INTEGER PRIMARY KEY, created INTEGER NOT NULL DEFAULT (unixepoch()), ended INTEGER,
 cutoff INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'analyse',
 batches INTEGER NOT NULL DEFAULT 0, prompt INTEGER NOT NULL DEFAULT 0,
 generated INTEGER NOT NULL DEFAULT 0, unknown INTEGER NOT NULL DEFAULT 0,
 elapsed INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX yume_current ON yume_cycles((1)) WHERE state IN ('analyse','rapport');
CREATE TABLE yume_queue(cycle INTEGER NOT NULL, seq INTEGER NOT NULL, PRIMARY KEY(cycle,seq));
CREATE TABLE yume_seen(key TEXT PRIMARY KEY);
CREATE TABLE yume_batch(cycle INTEGER PRIMARY KEY, nonce TEXT NOT NULL, payload TEXT NOT NULL);
CREATE TABLE yume_proposals(
 id INTEGER PRIMARY KEY, cycle INTEGER NOT NULL, kind TEXT NOT NULL, change TEXT NOT NULL,
 data TEXT NOT NULL, fingerprint TEXT NOT NULL, state TEXT NOT NULL DEFAULT 'à valider',
 target TEXT, before TEXT, applied TEXT,
 UNIQUE(cycle,fingerprint)
);
PRAGMA user_version=2;
