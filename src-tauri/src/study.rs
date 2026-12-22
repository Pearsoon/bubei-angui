use rusqlite::{params, Connection, Result};
use serde::{Deserialize, Serialize};

pub fn migrate(db: &mut Connection) -> Result<()> {
    db.pragma_update(None, "foreign_keys", true)?;
    let tx = db.transaction()?;
    let version = tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))?;
    if !(0..=2).contains(&version) {
        return Err(rusqlite::Error::InvalidQuery);
    }
    if version == 0 {
        tx.execute_batch(include_str!("init.sql"))?;
    }
    if version < 2 {
        tx.execute_batch(include_str!("v2.sql"))?;
    }
    tx.commit()
}

#[derive(Serialize, Debug)]
pub struct Card {
    id: i64,
    position: i64,
    total: i64,
    kind: String,
    stem: String,
    choices: String,
    favorite: bool,
    choice: Option<i64>,
    answer: Option<i64>,
    explanation: Option<String>,
    correct: Option<i64>,
    answered: i64,
    pending: Option<i64>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    Open,
    Answer { id: i64, choice: i64 },
    Jump { id: i64, position: i64 },
    Finish { id: i64 },
}

pub fn set_favorite(db: &Connection, bank: i64, mode: &str, id: i64, favorite: bool) -> Result<()> {
    let changed = db.execute(
        "UPDATE questions SET favorite=?4 WHERE bank=?1 AND id=?3 AND EXISTS (
             SELECT 1 FROM rounds WHERE bank=?1 AND mode=?2 AND active=1 AND question=?3
         )",
        params![bank, mode, id, favorite],
    )?;
    if changed != 1 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(())
}

#[derive(Serialize, Debug, PartialEq)]
pub struct SheetItem {
    kind: String,
    correct: Option<bool>,
}

pub fn answer_sheet(db: &Connection, bank: i64, mode: &str) -> Result<Vec<SheetItem>> {
    let mut stmt = db.prepare(
        "SELECT q.kind,r.choice=q.answer FROM rounds r JOIN questions q ON r.question=q.id
         WHERE r.bank=?1 AND r.mode=?2 ORDER BY r.position",
    )?;
    let rows = stmt.query_map(params![bank, mode], |r| {
        Ok(SheetItem { kind: r.get(0)?, correct: r.get(1)? })
    })?;
    rows.collect()
}

fn current(db: &Connection, bank: i64, mode: &str) -> Result<Card> {
    // Only the completion screen needs the score. Keep normal turns on the
    // small rounds table instead of joining every question on each tap.
    // Only search for an earlier gap when there is no later unanswered question.
    db.prepare_cached(
        "SELECT q.id,r.position,s.total,
                q.stem,q.choices,q.favorite,r.choice,
                CASE WHEN r.choice IS NOT NULL THEN q.answer END,
                CASE WHEN r.choice IS NOT NULL THEN q.explanation END,
                CASE WHEN s.answered=s.total THEN (
                    SELECT count(*) FROM rounds a JOIN questions b ON b.id=a.question
                    WHERE a.mode=?1 AND a.bank=?2 AND a.choice=b.answer
                ) END,
                q.kind,s.answered,
                coalesce((
                    SELECT min(position) FROM rounds
                    WHERE mode=?1 AND bank=?2 AND position>r.position AND choice IS NULL
                ), CASE WHEN s.answered < s.total THEN (
                    SELECT min(position) FROM rounds WHERE mode=?1 AND bank=?2 AND choice IS NULL
                ) END)
         FROM rounds r JOIN questions q ON q.id=r.question
         CROSS JOIN (
             SELECT count(*) AS total, count(choice) AS answered
             FROM rounds WHERE mode=?1 AND bank=?2
         ) s WHERE r.mode=?1 AND r.bank=?2 AND r.active=1",
    )?.query_row(
        params![mode, bank],
        |r| {
            Ok(Card {
                id: r.get(0)?,
                position: r.get(1)?,
                total: r.get(2)?,
                stem: r.get(3)?,
                choices: r.get(4)?,
                favorite: r.get(5)?,
                choice: r.get(6)?,
                answer: r.get(7)?,
                explanation: r.get(8)?,
                correct: r.get(9)?,
                kind: r.get(10)?,
                answered: r.get(11)?,
                pending: r.get(12)?,
            })
        },
    )
}

pub fn act(db: &mut Connection, bank: i64, mode: &str, action: Action) -> Result<Option<Card>> {
    use rusqlite::Error::InvalidQuery;
    let tx = db.transaction()?;
    if matches!(action, Action::Open) {
        let (filter, order) = match mode {
            "ordered" => ("1", "id"),
            "random" => ("1", "random()"),
            "wrong" => ("wrong", "id"),
            "favorites" => ("favorite", "id"),
            _ => return Err(InvalidQuery),
        };
        // Keep the ordered cursor; review rounds snapshot the current list on entry.
        let resume = mode == "ordered"
            && tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM rounds WHERE mode=?1 AND bank=?2)",
                params![mode, bank],
                |r| r.get::<_, bool>(0),
            )?;
        if !resume {
            tx.execute(
                "DELETE FROM rounds WHERE mode=?1 AND bank=?2",
                params![mode, bank],
            )?;
            let inserted=tx.execute(&format!(
                "INSERT INTO rounds(mode,position,question,active,bank)
                 SELECT ?1,n,id,n=1,?2 FROM (
                   SELECT id,row_number() OVER(ORDER BY {order}) n FROM questions WHERE bank=?2 AND {filter}
                 )"),params![mode,bank])?;
            if inserted == 0 {
                tx.commit()?;
                return Ok(None);
            }
        }
    } else {
        // Validate only the active row here. Aggregate the round once, after the write.
        let (active, answered): (i64, bool) = tx.prepare_cached(
            "SELECT question,choice IS NOT NULL FROM rounds
             WHERE bank=?1 AND mode=?2 AND active=1",
        )?.query_row(
            params![bank, mode],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        match action {
            Action::Answer { id, choice } if id == active && !answered => {
                let (kind, count, answer): (String, usize, i64) = tx.query_row(
                    "SELECT kind,json_array_length(choices),answer FROM questions WHERE id=?1 AND bank=?2",
                    params![id, bank],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )?;
                if !crate::banks::valid_choice(&kind, count, choice) {
                    return Err(InvalidQuery);
                }
                tx.execute(
                    "INSERT INTO attempts(question,choice,correct) VALUES(?1,?2,?3)",
                    params![id, choice, answer == choice],
                )?;
                tx.execute(
                    "UPDATE questions SET wrong=?2 WHERE id=?1 AND wrong<>?2",
                    params![id, answer != choice],
                )?;
                tx.execute(
                    "UPDATE rounds SET choice=?3 WHERE mode=?1 AND bank=?2 AND active=1",
                    params![mode, bank, choice],
                )?;
            }
            Action::Finish { id } if id == active && answered => {
                if tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM rounds WHERE mode=?1 AND bank=?2 AND choice IS NULL)",
                    params![mode, bank],
                    |r| r.get::<_, bool>(0),
                )? {
                    return Err(InvalidQuery);
                }
                tx.execute(
                    "DELETE FROM rounds WHERE mode=?1 AND bank=?2",
                    params![mode, bank],
                )?;
                tx.commit()?;
                return Ok(None);
            }
            Action::Jump { id, position } if id == active => {
                tx.execute(
                    "UPDATE rounds SET active=0 WHERE mode=?1 AND bank=?2 AND active=1",
                    params![mode, bank],
                )?;
                if tx.execute(
                    "UPDATE rounds SET active=1 WHERE mode=?1 AND bank=?2 AND position=?3",
                    params![mode, bank, position],
                )? != 1 {
                    return Err(InvalidQuery);
                }
            }
            _ => return Err(InvalidQuery),
        }
    }
    let card = current(&tx, bank, mode)?;
    tx.commit()?;
    Ok(Some(card))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::banks::{import, overview, remove, select, Question};
    use Action::*;

    fn sample() -> Question {
        Question {
            kind: "单选题".into(),
            stem: "测试".into(),
            choices: vec!["甲".into(), "乙".into()],
            answer: 1,
            explanation: String::new(),
        }
    }

    #[test]
    fn independent_banks_and_atomic_import() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        migrate(&mut db)?;
        assert!(overview(&db)?.is_empty());
        import(&mut db, "题库 A", &[sample(), sample()])?;
        let a = act(&mut db, 1, "ordered", Open)?.unwrap().id;
        set_favorite(&db, 1, "ordered", a, true)?;
        act(&mut db, 1, "ordered", Answer { id: a, choice: 0 })?;
        act(&mut db, 1, "ordered", Jump { id: a, position: 2 })?;
        let mut bad = sample();
        bad.answer = 3;
        assert!(import(&mut db, "题库 B", &[sample(), bad]).is_err());
        assert!(import(&mut db, "题库 A", &[sample()]).is_err());
        assert_eq!(overview(&db)?.len(), 1);
        let mut multi = sample();
        multi.kind = "多选题".into();
        multi.answer = 3;
        import(&mut db, "题库 B", &[multi])?;
        let b = &overview(&db)?[0];
        assert_eq!(
            (b.id, b.wrong, b.favorites, b.today, b.done),
            (2, 0, 0, 0, 0)
        );
        for mode in ["wrong", "favorites"] {
            assert!(act(&mut db, 2, mode, Open)?.is_none());
            assert_eq!(act(&mut db, 1, mode, Open)?.unwrap().id, a);
        }
        let id = act(&mut db, 2, "ordered", Open)?.unwrap().id;
        assert!(set_favorite(&db, 2, "ordered", a, false).is_err());
        assert!(act(&mut db, 2, "ordered", Answer { id, choice: 4 }).is_err());
        assert_eq!(
            act(&mut db, 2, "ordered", Answer { id, choice: 3 })?
                .unwrap()
                .correct,
            Some(1)
        );
        select(&db, 1)?;
        let a = &overview(&db)?[0];
        assert_eq!(
            (a.id, a.correct, a.today, a.wrong, a.favorites),
            (1, 0, 1, 1, 1)
        );
        assert_eq!(act(&mut db, 1, "ordered", Open)?.unwrap().position, 2);
        remove(&mut db, 1, "题库 A")?;
        assert_eq!(overview(&db)?[0].correct, 1);
        assert_eq!(act(&mut db, 2, "ordered", Open)?.unwrap().choice, Some(3));
        remove(&mut db, 2, "题库 B")?;
        assert!(overview(&db)?.is_empty());
        Ok(())
    }

    #[test]
    fn daily_counts_use_local_midnight_and_count_each_attempt() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        migrate(&mut db)?;
        import(&mut db, "跨日统计", &[sample(), sample(), sample()])?;
        db.execute_batch(
            "INSERT INTO attempts(question,choice,correct,answered_at) VALUES
             (1,1,1,unixepoch('now','localtime','start of day','utc')-1),
             (2,0,0,unixepoch('now','localtime','start of day','utc')),
             (2,1,1,unixepoch('now','localtime','start of day','+1 day','utc')-1),
             (2,1,1,unixepoch('now','localtime','start of day','+1 day','utc'));",
        )?;
        let s = &overview(&db)?[0];
        assert_eq!((s.total, s.done, s.today, s.correct), (3, 2, 2, 1));
        Ok(())
    }

    #[test]
    fn favorite_writes_only_affect_the_current_question() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        migrate(&mut db)?;
        import(&mut db, "收藏测试", &[sample(), sample()])?;
        let mode = "ordered";
        let id = act(&mut db, 1, mode, Open)?.unwrap().id;
        set_favorite(&db, 1, mode, id, true)?;
        set_favorite(&db, 1, mode, id, true)?;
        assert!(current(&db, 1, mode)?.favorite);
        let next = act(&mut db, 1, mode, Jump { id, position: 2 })?.unwrap();
        assert!(set_favorite(&db, 1, mode, id, false).is_err());
        assert!(!next.favorite);
        let round = act(&mut db, 1, "favorites", Open)?.unwrap();
        assert_eq!((round.id, round.total), (id, 1));
        set_favorite(&db, 1, "favorites", id, false)?;
        assert!(!current(&db, 1, "favorites")?.favorite);
        assert_eq!(current(&db, 1, mode)?.position, 2);
        let stats = &overview(&db)?[0];
        assert_eq!((stats.favorites, stats.today, stats.done), (0, 0, 0));
        Ok(())
    }

    #[test]
    fn jumps_preserve_gaps_and_only_submissions_count() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        migrate(&mut db)?;
        let multi = Question { kind: "多选题".into(), answer: 3, ..sample() };
        let judge = Question { kind: "判断题".into(), ..sample() };
        import(&mut db, "跳题", &[sample(), multi, judge])?;
        let mode = "ordered";
        let id = act(&mut db, 1, mode, Open)?.unwrap().id;
        assert!(act(&mut db, 1, mode, Jump { id, position: 4 }).is_err());
        let last = act(&mut db, 1, mode, Jump { id, position: 3 })?.unwrap();
        assert_eq!((last.position, last.answered, last.answer), (3, 0, None));
        assert!(act(&mut db, 1, mode, Answer { id, choice: 1 }).is_err());
        let id = last.id;
        act(&mut db, 1, mode, Answer { id, choice: 0 })?;
        assert!(act(&mut db, 1, mode, Finish { id }).is_err());
        assert_eq!(act(&mut db, 1, mode, Open)?.unwrap().position, 3);
        let id = act(&mut db, 1, mode, Jump { id, position: 1 })?.unwrap().id;
        let first = act(&mut db, 1, mode, Answer { id, choice: 1 })?.unwrap();
        assert_eq!((first.answered, first.correct, first.pending), (2, None, Some(2)));
        assert_eq!(answer_sheet(&db, 1, mode)?, vec![
            SheetItem { kind: "单选题".into(), correct: Some(true) },
            SheetItem { kind: "多选题".into(), correct: None },
            SheetItem { kind: "判断题".into(), correct: Some(false) },
        ]);
        act(&mut db, 1, "wrong", Open)?;
        assert_eq!(answer_sheet(&db, 1, "wrong")?, vec![
            SheetItem { kind: "判断题".into(), correct: None },
        ]);
        let id = act(&mut db, 1, mode, Jump { id, position: 2 })?.unwrap().id;
        let last = act(&mut db, 1, mode, Answer { id, choice: 1 })?.unwrap();
        assert_eq!((last.answered, last.correct, last.pending), (3, Some(1), None));
        assert!(act(&mut db, 1, mode, Finish { id })?.is_none());
        assert!(answer_sheet(&db, 1, mode)?.is_empty());
        assert_eq!(overview(&db)?[0].today, 3);
        Ok(())
    }

    #[test]
    fn next_unanswered_skips_reviewed_positions_and_wraps() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        migrate(&mut db)?;
        import(&mut db, "补题", &[sample(), sample(), sample(), sample(), sample()])?;
        let mode = "ordered";
        let mut card = act(&mut db, 1, mode, Open)?.unwrap();
        for (position, next) in [(3, 4), (2, 4), (5, 1), (4, 1)] {
            card = act(&mut db, 1, mode, Jump { id: card.id, position })?.unwrap();
            card = act(&mut db, 1, mode, Answer { id: card.id, choice: 1 })?.unwrap();
            assert_eq!(card.pending, Some(next));
        }
        let resumed = act(&mut db, 1, mode, Open)?.unwrap();
        assert_eq!((resumed.position, resumed.pending, resumed.answered), (4, Some(1), 4));
        assert!(act(&mut db, 1, mode, Finish { id: resumed.id }).is_err());
        Ok(())
    }

    #[test]
    fn upgrade_keeps_previous_cursor() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("init.sql"))?;
        db.execute_batch(
            "INSERT INTO banks VALUES (1,'旧题库');
            INSERT INTO questions VALUES (1,1,'测试','[1,2]',1,'',1,1);
            INSERT INTO rounds VALUES('ordered',1,1,0,1);
            INSERT INTO attempts(question,choice,correct) VALUES(1,0,0);",
        )?;
        migrate(&mut db)?;
        migrate(&mut db)?;
        let s = &overview(&db)?[0];
        assert_eq!((s.done, s.favorites, s.wrong, s.resume), (1, 1, 1, true));
        assert_eq!(
            db.query_row("SELECT choice FROM rounds WHERE bank=1", [], |r| r
                .get::<_, i64>(0))?,
            0
        );
        Ok(())
    }

    #[test]
    fn answers_are_atomic_and_resume_survives_reopening() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("bubei-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("study.sqlite3");
        {
            let mut db = Connection::open(&path)?;
            migrate(&mut db)?;
            import(&mut db, "甲", &[sample(), sample()])?;
            let first = act(&mut db, 1, "ordered", Open)?.unwrap();
            assert!(first.answer.is_none());
            let id = first.id;
            assert!(act(&mut db, 1, "ordered", Answer { id, choice: 90 }).is_err());
            let result = act(&mut db, 1, "ordered", Answer { id, choice: 0 })?.unwrap();
            assert_eq!(result.answer, Some(1));
            assert!(act(&mut db, 1, "ordered", Answer { id, choice: 1 }).is_err());
            set_favorite(&db, 1, "ordered", id, true)?;
            act(&mut db, 1, "ordered", Jump { id, position: 2 })?;
        }
        {
            let mut db = Connection::open(&path)?;
            migrate(&mut db)?;
            let stats = &overview(&db)?[0];
            assert_eq!(
                (stats.today, stats.done, stats.favorites, stats.wrong),
                (1, 1, 1, 1)
            );
            assert_eq!(act(&mut db, 1, "ordered", Open)?.unwrap().position, 2);
            let id = act(&mut db, 1, "wrong", Open)?.unwrap().id;
            let review = act(&mut db, 1, "wrong", Answer { id, choice: 1 })?.unwrap();
            assert_eq!((review.correct, review.total), (Some(1), 1));
            assert!(act(&mut db, 1, "wrong", Finish { id })?.is_none());
            assert!(act(&mut db, 1, "wrong", Open)?.is_none());
            assert_eq!(act(&mut db, 1, "favorites", Open)?.unwrap().id, id);
            assert_eq!(overview(&db)?[0].correct, 1);
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
        Ok(())
    }
}
