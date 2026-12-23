-- Banks are imported and removed as a whole. Count legacy data once, then
-- maintain changes in the same transactions as the original records.
CREATE TABLE bank_stats(
    bank INTEGER PRIMARY KEY REFERENCES banks(id) ON DELETE CASCADE,
    total INTEGER NOT NULL,
    done INTEGER NOT NULL DEFAULT 0,
    wrong INTEGER NOT NULL DEFAULT 0,
    favorites INTEGER NOT NULL DEFAULT 0
);
INSERT INTO bank_stats(bank,total,done,wrong,favorites)
    SELECT q.bank,count(*),sum(EXISTS(SELECT 1 FROM attempts WHERE question=q.id)),
           sum(q.wrong),sum(q.favorite)
    FROM questions q GROUP BY q.bank;

CREATE TRIGGER question_flags AFTER UPDATE OF wrong,favorite ON questions
WHEN new.wrong<>old.wrong OR new.favorite<>old.favorite
BEGIN
    UPDATE bank_stats SET wrong=wrong+new.wrong-old.wrong,
                          favorites=favorites+new.favorite-old.favorite
    WHERE bank=new.bank;
END;
CREATE TRIGGER first_attempt AFTER INSERT ON attempts
WHEN NOT EXISTS(SELECT 1 FROM attempts WHERE question=new.question AND id<>new.id)
BEGIN
    UPDATE bank_stats SET done=done+1 WHERE bank=(SELECT bank FROM questions WHERE id=new.question);
END;

CREATE TABLE preferences(
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    auto_next INTEGER NOT NULL CHECK(auto_next IN (0,1)),
    delay_tenths INTEGER NOT NULL CHECK(delay_tenths BETWEEN 0 AND 30),
    scale INTEGER NOT NULL CHECK(scale BETWEEN 1 AND 150)
);
PRAGMA user_version=4;
