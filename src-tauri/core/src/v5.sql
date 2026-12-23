-- NULL keeps existing rounds, shuffled lists and review snapshots fully materialized.
ALTER TABLE round_progress ADD COLUMN first_id INTEGER;
PRAGMA user_version=5;
