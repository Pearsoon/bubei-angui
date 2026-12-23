-- bank_question has the same key and also enforces the composite foreign key.
DROP INDEX IF EXISTS by_bank;
CREATE TABLE round_progress(
    bank INTEGER NOT NULL REFERENCES banks(id) ON DELETE CASCADE,
    mode TEXT NOT NULL,
    total INTEGER NOT NULL CHECK(total > 0),
    answered INTEGER NOT NULL DEFAULT 0 CHECK(answered BETWEEN 0 AND total),
    correct INTEGER NOT NULL DEFAULT 0 CHECK(correct BETWEEN 0 AND answered),
    PRIMARY KEY(bank,mode)
) WITHOUT ROWID;
INSERT INTO round_progress(bank,mode,total,answered,correct)
    SELECT r.bank,r.mode,count(*),count(r.choice),count(*) FILTER (WHERE r.choice=q.answer)
    FROM rounds r JOIN questions q ON q.id=r.question
    GROUP BY r.bank,r.mode;
PRAGMA user_version=3;
