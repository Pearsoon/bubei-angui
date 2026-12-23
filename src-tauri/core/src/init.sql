CREATE TABLE banks(id INTEGER PRIMARY KEY, title TEXT NOT NULL);
CREATE TABLE questions(
    id INTEGER PRIMARY KEY, bank INTEGER NOT NULL REFERENCES banks(id),
    stem TEXT NOT NULL, choices TEXT NOT NULL CHECK(json_valid(choices)),
    answer INTEGER NOT NULL, explanation TEXT NOT NULL,
    favorite INTEGER NOT NULL DEFAULT 0, wrong INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX by_bank ON questions(bank, id);
CREATE TABLE attempts(
    id INTEGER PRIMARY KEY, question INTEGER NOT NULL REFERENCES questions(id),
    choice INTEGER NOT NULL, correct INTEGER NOT NULL, answered_at INTEGER NOT NULL DEFAULT(unixepoch())
);
CREATE INDEX by_question ON attempts(question);
CREATE INDEX by_date ON attempts(answered_at);
CREATE TABLE rounds(
    mode TEXT NOT NULL, position INTEGER NOT NULL, question INTEGER NOT NULL REFERENCES questions(id),
    choice INTEGER, active INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(mode,position)
);
CREATE UNIQUE INDEX current_position ON rounds(mode) WHERE active=1;
PRAGMA user_version=1;
