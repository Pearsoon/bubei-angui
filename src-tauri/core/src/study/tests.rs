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
fn reading_is_independent_of_answers_and_resumes_by_question() -> Result<()> {
    let mut store = crate::Store::open(":memory:")?;
    let last = Question { explanation: "解析".into(), ..sample() };
    import(&mut store.conn, "背题", &[sample(), sample(), last])?;
    let mode = "ordered";
    let id = store.practice(1, mode, Open)?.unwrap().id;
    store.practice(1, mode, Answer { id, choice: 0 })?;
    assert_eq!(store.answer_sheet(1, mode)?, [2, 0, 0]);
    let preview = store.practice(1, mode, Read { id, position: None })?.unwrap();
    assert_eq!((preview.choice, preview.answer, preview.resume), (None, Some(1), None));
    let last = store.practice(1, mode, Read { id, position: Some(3) })?.unwrap();
    assert_eq!((last.id, last.explanation.as_deref()), (3, Some("解析")));
    assert!(store.practice(1, mode, Read { id, position: Some(4) }).is_err());
    assert!(store.practice(1, mode, Answer { id, choice: 1 }).is_err());
    assert!(store.set_favorite(1, mode, id, true).is_err());
    store.set_favorite(1, mode, last.id, true)?;
    assert_eq!(store.answer_sheet(1, mode)?, [2, 0, 0]);
    let stats = &store.overview()?[0];
    assert_eq!((stats.done, stats.wrong, stats.today, stats.favorites), (1, 1, 1, 1));
    let first = store.practice(1, mode, Open)?.unwrap();
    assert_eq!((first.id, first.choice), (id, Some(0)));
    let preview = store.practice(1, mode, Read { id, position: None })?.unwrap();
    assert_eq!(preview.resume, Some(3));
    let back = store.practice(1, mode, Jump { id, position: 3 })?.unwrap();
    assert_eq!((back.choice, back.answer, back.explanation), (None, None, None));
    for mode in ["wrong", "random", "favorites"] {
        let first = store.practice(1, mode, Open)?.unwrap();
        let read = store.practice(1, mode, Read { id: first.id, position: Some(1) })?.unwrap();
        assert_eq!((read.id, read.answer), (first.id, Some(1)));
    }
    store.remove(1, "背题")?;
    assert_eq!(store.conn.query_row("SELECT count(*) FROM reading", [], |r| r.get::<_, i64>(0))?, 0);
    Ok(())
}

#[test]
fn reading_bookmarks_follow_review_membership() -> Result<()> {
    let mut store = crate::Store::open(":memory:")?;
    import(&mut store.conn, "复习", &[sample(), sample(), sample()])?;
    for (mode, flag) in [("wrong", "wrong"), ("favorites", "favorite")] {
        store.conn.execute(&format!("UPDATE questions SET {flag}=1"), [])?;
        store.practice(1, mode, Open)?;
        store.practice(1, mode, Read { id: 1, position: Some(3) })?;
        store.conn.execute(&format!("UPDATE questions SET {flag}=0 WHERE id=2"), [])?;
        store.practice(1, mode, Open)?;
        let preview = store.practice(1, mode, Read { id: 1, position: None })?.unwrap();
        assert_eq!(preview.resume, Some(2));
        store.conn.execute(&format!("UPDATE questions SET {flag}=0 WHERE id=3"), [])?;
        store.practice(1, mode, Open)?;
        let preview = store.practice(1, mode, Read { id: 1, position: None })?.unwrap();
        assert_eq!(preview.resume, None);
    }
    Ok(())
}

#[test]
fn refuse_unknown_schema_without_changing_it() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    for version in [-1, 999] {
        db.pragma_update(None, "user_version", version)?;
        assert!(migrate(&mut db).is_err());
        assert_eq!(db.query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))?, version);
    }
    Ok(())
}

#[test]
fn ordered_only_stores_visited_positions_and_handles_id_gaps() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    migrate(&mut db)?;
    import(&mut db, "其他", &[sample()])?;
    import(&mut db, "连续", &[sample(), sample(), sample(), sample()])?;
    let mode = "ordered";
    let first = act(&mut db, 2, mode, Open)?.unwrap();
    assert_eq!((first.id, first.total), (2, 4));
    assert_eq!(db.query_row("SELECT count(*) FROM rounds", [], |r| r.get::<_, i64>(0))?, 1);
    let id = first.id;
    assert!(act(&mut db, 2, mode, Jump { id, position: 0 }).is_err());
    let last = act(&mut db, 2, mode, Jump { id, position: 4 })?.unwrap();
    assert_eq!(last.id, 5);
    let last = act(&mut db, 2, mode, Answer { id: 5, choice: 1 })?.unwrap();
    assert_eq!(last.pending, Some(1));
    assert_eq!(answer_sheet(&db, 2, mode)?, [0, 0, 0, 1]);
    assert_eq!(db.query_row("SELECT count(*) FROM rounds", [], |r| r.get::<_, i64>(0))?, 2);
    assert_eq!(act(&mut db, 2, mode, Open)?.unwrap().position, 4);
    import(&mut db, "不连续", &[sample(), sample()])?;
    db.execute("UPDATE questions SET id=99 WHERE id=7", [])?;
    let id = act(&mut db, 3, mode, Open)?.unwrap().id;
    assert_eq!(act(&mut db, 3, mode, Jump { id, position: 2 })?.unwrap().id, 99);
    assert_eq!(answer_sheet(&db, 3, mode)?, [0, 0]);
    Ok(())
}

#[test]
fn sheet_tracks_committed_answers_and_resets_between_rounds() -> Result<()> {
    let mut store = crate::Store::open(":memory:")?;
    let judge = Question { kind: "判断题".into(), ..sample() };
    import(&mut store.conn, "状态", &[sample(), judge])?;
    let mode = "ordered";
    let first = store.practice(1, mode, Open)?.unwrap();
    assert_eq!(first.stem.as_deref(), Some("测试"));
    assert_eq!(store.answer_sheet(1, mode)?, [0, 8]);
    let id = first.id;
    assert!(store.practice(1, mode, Answer { id, choice: 3 }).is_err());
    assert_eq!(store.answer_sheet(1, mode)?, [0, 8]);
    let result = store.practice(1, mode, Answer { id, choice: 0 })?.unwrap();
    let json = serde_json::to_value(result).unwrap();
    assert!(json.get("stem").is_none() && json.get("choices").is_none());
    assert_eq!(json["answer"], 1);
    assert_eq!(store.answer_sheet(1, mode)?, [2, 8]);
    let last = store.practice(1, mode, Jump { id, position: 2 })?.unwrap();
    assert!(last.choices.is_some());
    let id = last.id;
    store.practice(1, mode, Answer { id, choice: 1 })?;
    assert_eq!(store.answer_sheet(1, mode)?, [2, 9]);
    store.practice(1, mode, Finish { id })?;
    assert!(store.answer_sheet(1, mode)?.is_empty());
    store.practice(1, "wrong", Open)?;
    assert_eq!(store.answer_sheet(1, "wrong")?, [0]);
    store.remove(1, "状态")?;
    assert!(store.answer_sheet(1, "wrong")?.is_empty());
    Ok(())
}

#[test]
fn sheet_refreshes_after_another_connection_answers() -> Result<()> {
    let path = std::env::temp_dir().join(format!("sheet-{}.sqlite", std::process::id()));
    {
        let mut a = crate::Store::open(&path)?;
        import(&mut a.conn, "练习", &[sample()])?;
        let id = a.practice(1, "ordered", Open)?.unwrap().id;
        let mut b = crate::Store::open(&path)?;
        assert_eq!(a.answer_sheet(1, "ordered")?, [0]);
        b.practice(1, "ordered", Answer { id, choice: 1 })?;
        assert_eq!(a.answer_sheet(1, "ordered")?, [1]);
    }
    std::fs::remove_file(path).unwrap();
    Ok(())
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
    assert!(remove(&mut db, 1, "已过期的名称").is_err());
    assert_eq!(answer_sheet(&db, 1, "ordered")?, [2,0]);
    assert_eq!(overview(&db)?[0].favorites, 1);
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
    assert!(current(&db, 1, mode, true)?.favorite);
    let next = act(&mut db, 1, mode, Jump { id, position: 2 })?.unwrap();
    assert!(set_favorite(&db, 1, mode, id, false).is_err());
    assert!(!next.favorite);
    let round = act(&mut db, 1, "favorites", Open)?.unwrap();
    assert_eq!((round.id, round.total), (id, 1));
    set_favorite(&db, 1, "favorites", id, false)?;
    assert!(!current(&db, 1, "favorites", true)?.favorite);
    assert_eq!(current(&db, 1, mode, true)?.position, 2);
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
    assert!(act(&mut db, 1, mode, Jump { id, position: 2 }).is_err());
    assert_eq!(current(&db, 1, mode, true)?.position, 3);
    assert!(act(&mut db, 1, mode, Answer { id, choice: 1 }).is_err());
    let id = last.id;
    act(&mut db, 1, mode, Answer { id, choice: 0 })?;
    assert!(act(&mut db, 1, mode, Finish { id }).is_err());
    assert_eq!(act(&mut db, 1, mode, Open)?.unwrap().position, 3);
    let id = act(&mut db, 1, mode, Jump { id, position: 1 })?.unwrap().id;
    let first = act(&mut db, 1, mode, Answer { id, choice: 1 })?.unwrap();
    assert_eq!((first.answered, first.correct, first.pending), (2, None, Some(2)));
    assert_eq!(answer_sheet(&db, 1, mode)?, [1, 4, 10]);
    act(&mut db, 1, "wrong", Open)?;
    assert_eq!(answer_sheet(&db, 1, "wrong")?, [8]);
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
    db.execute_batch(include_str!("../init.sql"))?;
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
        let s = &overview(&db)?[0];
        assert_eq!((s.done, s.wrong, s.today, s.correct, s.favorites), (1, 0, 2, 1, 1));
    }
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
    Ok(())
}

#[test]
fn upgrade_preserves_gaps_scores_and_mode_isolation() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    db.execute_batch(include_str!("../init.sql"))?;
    db.execute_batch(include_str!("../v2.sql"))?;
    db.execute_batch(
        "INSERT INTO banks VALUES(1,'旧题库');
         INSERT INTO questions(bank,stem,choices,answer,explanation)
             SELECT 1,'测试','[1,2]',1,'' FROM (VALUES(1),(2),(3));
         INSERT INTO rounds(bank,mode,position,question,choice,active) VALUES
         (1,'ordered',1,1,0,0), (1,'ordered',2,2,NULL,1), (1,'ordered',3,3,1,0),
         (1,'favorites',1,3,1,1);",
    )?;
    migrate(&mut db)?;
    migrate(&mut db)?;
    let before = act(&mut db, 1, "ordered", Open)?.unwrap();
    assert_eq!(before.pending, Some(2));
    assert_eq!((before.position, before.answered, before.correct), (2, 2, None));
    assert_eq!(current(&db, 1, "favorites", true)?.correct, Some(1));
    let action = || Answer { id: 2, choice: 1 };
    let after = act(&mut db, 1, "ordered", action())?.unwrap();
    assert_eq!((after.total, after.answered, after.correct, after.pending), (3, 3, Some(2), None));
    assert!(act(&mut db, 1, "ordered", action()).is_err());
    assert_eq!(overview(&db)?[0].today, 1);
    assert!(act(&mut db, 1, "favorites", Open)?.is_none());
    assert_eq!(current(&db, 1, "ordered", true)?.correct, Some(2));
    remove(&mut db, 1, "旧题库")?;
    import(&mut db, "新题库", &[sample()])?;
    let fresh = act(&mut db, 1, "ordered", Open)?.unwrap();
    assert_eq!((fresh.total, fresh.answered, fresh.correct), (1, 0, None));
    Ok(())
}

#[test]
fn failed_progress_update_rolls_back_entire_answer() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    migrate(&mut db)?;
    import(&mut db, "回滚", &[sample()])?;
    let id = act(&mut db, 1, "ordered", Open)?.unwrap().id;
    db.execute_batch(
        "CREATE TEMP TRIGGER fail_progress BEFORE UPDATE ON round_progress
         BEGIN SELECT RAISE(ABORT, 'write failed'); END;",
    )?;
    assert!(act(&mut db, 1, "ordered", Answer { id, choice: 0 }).is_err());
    let card = current(&db, 1, "ordered", true)?;
    assert_eq!((card.answered, card.choice), (0, None));
    let stats = &overview(&db)?[0];
    assert_eq!((stats.today, stats.wrong, stats.done), (0, 0, 0));
    Ok(())
}
