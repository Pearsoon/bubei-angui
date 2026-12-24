-- Review lists can change order or membership between visits.
CREATE TABLE reading(
    bank INTEGER NOT NULL, mode TEXT NOT NULL, question INTEGER NOT NULL,
    PRIMARY KEY(bank,mode),
    FOREIGN KEY(bank,question) REFERENCES questions(bank,id) ON DELETE CASCADE
) WITHOUT ROWID;
PRAGMA user_version=8;
