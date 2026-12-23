-- Empty v1 installs have no banks. Upgrades retain their previous questions and history.
ALTER TABLE questions ADD COLUMN kind TEXT NOT NULL DEFAULT '单选题';
UPDATE questions SET kind='判断题' WHERE json_array_length(choices)=2;
CREATE UNIQUE INDEX bank_titles ON banks(title COLLATE NOCASE);
CREATE UNIQUE INDEX bank_question ON questions(bank,id);
ALTER TABLE rounds RENAME TO old_rounds;
CREATE TABLE rounds(
    bank INTEGER NOT NULL, mode TEXT NOT NULL, position INTEGER NOT NULL, question INTEGER NOT NULL,
    choice INTEGER, active INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(bank,mode,position),
    FOREIGN KEY(bank,question) REFERENCES questions(bank,id)
);
INSERT INTO rounds(bank,mode,position,question,choice,active)
    SELECT q.bank,r.mode,r.position,r.question,r.choice,r.active
    FROM old_rounds r JOIN questions q ON q.id=r.question;
DROP TABLE old_rounds;
CREATE UNIQUE INDEX current_position ON rounds(bank,mode) WHERE active=1;
CREATE TABLE selected(singleton INTEGER PRIMARY KEY CHECK(singleton=1), bank INTEGER REFERENCES banks(id) ON DELETE SET NULL);
INSERT INTO selected VALUES(1,(SELECT min(id) FROM banks));
PRAGMA user_version=2;
