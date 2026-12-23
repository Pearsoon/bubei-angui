//! Release-only, opt-in measurements. No app database, WebView or external fixtures.
use super::*;
use std::{hint::black_box, time::Instant};

fn measure<T>(name: &str, mut run: impl FnMut() -> T) {
    black_box(run());
    let mut samples = [0u128; 21];
    for sample in &mut samples {
        let start = Instant::now();
        let value = black_box(run());
        *sample = start.elapsed().as_nanos();
        drop(value);
    }
    samples.sort_unstable();
    println!(
        "BENCH {name} median={:.2}us p95={:.2}us",
        samples[10] as f64 / 1000.0,
        samples[19] as f64 / 1000.0
    );
}

#[test]
#[ignore = "explicit performance run"]
fn study_workload() -> Result<()> {
    let rows: Vec<_> = (1..=10_000).map(|i| Question {
        kind: "单选题".into(),
        stem: format!("测试题目 {i}"),
        choices: vec!["甲".into(), "乙".into(), "丙".into(), "丁".into()],
        answer: 1,
        explanation: String::new(),
    }).collect();
    let mut db = Store::open(":memory:")?;
    // Keep the imported rows: every sample adds one bank of the same size.
    let mut bank = 0;
    measure("import_10000", || {
        bank += 1;
        db.import(&bank.to_string(), &rows).unwrap()
    });
    let mode = "ordered";
    let mut card = db.practice(bank, mode, Action::Open)?.unwrap();
    assert_eq!(card.total, 10_000);
    let mut position = 1;
    measure("answer_and_jump", || {
        let id = card.id;
        db.practice(bank, mode, Action::Answer { id, choice: 1 }).unwrap();
        position += 1;
        card = db.practice(bank, mode, Action::Jump { id, position }).unwrap().unwrap();
    });
    let stats = db.overview()?;
    assert_eq!((stats.len(), stats[0].done, stats[0].wrong), (22, 22, 0));
    measure("overview_22_banks", || db.overview().unwrap());
    let sheet = db.answer_sheet(bank, mode)?;
    assert_eq!((sheet.len(), sheet[21], sheet[22]), (10_000, 1, 0));
    measure("sheet_10000", || db.answer_sheet(bank, mode).unwrap());
    let template = include_bytes!("../../template.xlsx");
    let mut sample = vec![vec!["练习说明".to_string(); 12]; 49];
    sample.push(["题目", "选项一", "选项二", "正确答案（必填）"].map(String::from).to_vec());
    assert_eq!(detect_header(&sample).score, 10);
    measure("header_50", || detect_header(black_box(&sample)));
    let mut table = vec![sample.pop().unwrap()];
    table.extend(rows.iter().map(|q| vec![q.stem.clone(), "甲".into(), "乙".into(), "B".into()]));
    measure("profile_10000", || recognition::profile(black_box(&table)));
    measure("xlsx_template", || read_source("sample.xlsx", &template[..]).unwrap());
    Ok(())
}
