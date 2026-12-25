ALTER TABLE preferences ADD COLUMN shuffle_choices INTEGER NOT NULL DEFAULT 0 CHECK(shuffle_choices IN (0,1));
PRAGMA user_version=6;
