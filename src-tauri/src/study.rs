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
    correct: i64,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    Open,
    Answer { id: i64, choice: i64 },
    Favorite { id: i64 },
    Move { id: i64, step: i64 },
}

fn current(db: &Connection, bank: i64, mode: &str) -> Result<Card> {
    db.query_row(
        "SELECT q.id,r.position,(SELECT count(*) FROM rounds WHERE mode=?1 AND bank=?2),
                q.stem,q.choices,q.favorite,r.choice,
                CASE WHEN r.choice IS NOT NULL THEN q.answer END,
                CASE WHEN r.choice IS NOT NULL THEN q.explanation END,
                (SELECT count(*) FROM rounds a JOIN questions b ON a.question=b.id
                 WHERE a.mode=?1 AND a.bank=?2 AND a.choice=b.answer),q.kind
         FROM rounds r JOIN questions q ON q.id=r.question WHERE r.mode=?1 AND r.bank=?2 AND r.active=1",
        params![mode,bank],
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
        let c = current(&tx, bank, mode)?;
        match action {
            Action::Answer { id, choice } if id == c.id && c.choice.is_none() => {
                let choices: Vec<String> =
                    serde_json::from_str(&c.choices).map_err(|_| InvalidQuery)?;
                if !crate::banks::valid_choice(&c.kind, choices.len(), choice) {
                    return Err(InvalidQuery);
                }
                let changed = tx.execute(
                    "INSERT INTO attempts(question,choice,correct)
                     SELECT id,?2,answer=?2 FROM questions
                     WHERE id=?1 AND bank=?3",
                    params![id, choice, bank],
                )?;
                if changed != 1 {
                    return Err(InvalidQuery);
                }
                tx.execute(
                    "UPDATE questions SET wrong=answer!=?2 WHERE id=?1",
                    params![id, choice],
                )?;
                tx.execute(
                    "UPDATE rounds SET choice=?3 WHERE mode=?1 AND bank=?2 AND active=1",
                    params![mode, bank, choice],
                )?;
            }
            Action::Favorite { id } if id == c.id => {
                tx.execute(
                    "UPDATE questions SET favorite=NOT favorite WHERE id=?1",
                    [id],
                )?;
            }
            Action::Move { id, step }
                if id == c.id && (step == -1 || step == 1 && c.choice.is_some()) =>
            {
                let next = c.position + step;
                if next < 1 {
                    return Err(InvalidQuery);
                }
                if next > c.total {
                    tx.execute(
                        "DELETE FROM rounds WHERE mode=?1 AND bank=?2",
                        params![mode, bank],
                    )?;
                    tx.commit()?;
                    return Ok(None);
                }
                tx.execute(
                    "UPDATE rounds SET active=0 WHERE mode=?1 AND bank=?2 AND active=1",
                    params![mode, bank],
                )?;
                tx.execute(
                    "UPDATE rounds SET active=1 WHERE mode=?1 AND bank=?2 AND position=?3",
                    params![mode, bank, next],
                )?;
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
        act(&mut db, 1, "ordered", Favorite { id: a })?;
        act(&mut db, 1, "ordered", Answer { id: a, choice: 0 })?;
        act(&mut db, 1, "ordered", Move { id: a, step: 1 })?;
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
        assert!(act(&mut db, 2, "ordered", Favorite { id: a }).is_err());
        assert!(act(&mut db, 2, "ordered", Answer { id, choice: 4 }).is_err());
        assert_eq!(
            act(&mut db, 2, "ordered", Answer { id, choice: 3 })?
                .unwrap()
                .correct,
            1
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
            act(&mut db, 1, "ordered", Favorite { id })?;
            act(&mut db, 1, "ordered", Move { id, step: 1 })?;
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
            assert_eq!((review.correct, review.total), (1, 1));
            assert!(act(&mut db, 1, "wrong", Move { id, step: 1 })?.is_none());
            assert!(act(&mut db, 1, "wrong", Open)?.is_none());
            assert_eq!(act(&mut db, 1, "favorites", Open)?.unwrap().id, id);
            assert_eq!(overview(&db)?[0].correct, 1);
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
        Ok(())
    }
}
