use super::*;

const NOW: i64 = 1_801_000_000;
fn call(db: &Connection, route: &str, input: Value, now: i64) -> Result<Value> {
    let (method, path) = route.split_once(' ').unwrap();
    handle(db, "agent", method, path, &input, now)
}
fn db() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(SCHEMA).unwrap();
    call(&db, "PATCH /settings", json!({"name":"Kontraktor"}), 0).unwrap();
    for name in ["Odběratel A", "Odběratel B"] {
        call(
            &db,
            "POST /customers",
            json!({"name":name,"rate":120000}),
            0,
        )
        .unwrap();
    }
    db
}
fn month(name: &str) -> (i64, i64) {
    reports::bounds(&json!(name), "Europe/Prague").unwrap()
}
fn report(db: &Connection, month: &str) -> Value {
    call(
        db,
        "GET /reports/monthly",
        json!({"month":month, "customer_id":"1"}),
        NOW,
    )
    .unwrap()
}
fn manual(db: &Connection, start: i64, end: i64) -> Result<Value> {
    call(
        db,
        "POST /entries",
        json!({"customer_id":1,"start":start,"end":end}),
        NOW,
    )
}

#[test]
fn settings_are_validated() {
    let db = db();
    for input in [
        json!({"name":"  "}),
        json!({"timezone":"Unknown"}),
        json!({"name":null}),
    ] {
        assert_eq!(
            call(&db, "PATCH /settings", input, 0).unwrap_err().status,
            422
        );
    }
    let settings = call(&db, "GET /settings", json!({}), 0).unwrap();
    assert_eq!(settings["name"], "Kontraktor");
    assert_eq!(settings["timezone"], "Europe/Prague");
    assert!(settings["last_customer_id"].is_null());
}

#[test]
fn concurrent_timers_archive_and_snapshot_rate() {
    let db = db();
    let t = month("2026-01").0;
    let start = |id: i64| call(&db, "POST /timers", json!({"customer_id":id}), t);
    start(1).unwrap();
    assert_eq!(start(1).unwrap_err().status, 409);
    start(2).unwrap();
    assert_eq!(
        call(&db, "GET /settings", json!({}), t).unwrap()["last_customer_id"],
        2
    );
    assert_eq!(
        call(&db, "GET /timers", json!({}), t)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let archive = || call(&db, "PATCH /customers/2", json!({"archived":true}), t + 100);
    assert_eq!(archive().unwrap_err().status, 409);
    call(&db, "PATCH /customers/2", json!({"rate":99000}), t + 5).unwrap();
    call(
        &db,
        "PATCH /timers/2",
        json!({"note":"Řešení požadavku"}),
        t + 10,
    )
    .unwrap();
    let stopped = call(&db, "POST /timers/2/stop", json!({}), t + 30).unwrap();
    assert_eq!(stopped["rate"], 120000);
    assert_eq!(stopped["note"], "Řešení požadavku");
    assert_eq!(stopped["end"], t + 30);
    assert_eq!(stopped["version"], 3);
    archive().unwrap();
    assert!(call(&db, "GET /settings", json!({}), t).unwrap()["last_customer_id"].is_null());
    assert_eq!(start(2).unwrap_err().status, 409);
    assert_eq!(
        call(&db, "GET /entries", json!({"q":"řešení"}), t + 100).unwrap()[0],
        stopped
    );
    call(
        &db,
        "PATCH /customers/2",
        json!({"archived":false}),
        t + 100,
    )
    .unwrap();
    assert_eq!(
        call(&db, "POST /timers", json!({"customer_id":2}), t + 100).unwrap()["rate"],
        99000
    );
    assert_eq!(report(&db, "2026-01")["incomplete"], true);
    assert_eq!(report(&db, "2025-12")["incomplete"], false);
    assert_eq!(report(&db, "2028-01")["incomplete"], false);
}

#[test]
fn revision_version_storno_and_overlap() {
    let db = db();
    let t = month("2026-02").0;
    let a = manual(&db, t, t + 30).unwrap();
    manual(&db, t + 30, t + 60).unwrap();
    for (start, end) in [
        (t - 1, t + 1),
        (t, t + 60),
        (t + 25, t + 40),
        (t + 45, t + 46),
    ] {
        assert_eq!(manual(&db, start, end).unwrap_err().status, 409);
    }
    for (start, end) in [(0, 0), (NOW, NOW + 1), (t, t - 1)] {
        assert_eq!(manual(&db, start, end).unwrap_err().status, 422);
    }
    let edit = || {
        call(
            &db,
            "PATCH /entries/1",
            json!({"note":"Oprava","version":1}),
            NOW,
        )
    };
    let b = edit().unwrap();
    assert_eq!(edit().unwrap_err().status, 409);
    call(&db, "POST /entries/1/cancel", json!({"version":2}), NOW).unwrap();
    let revisions = call(&db, "GET /entries/1/revisions", json!({}), NOW).unwrap();
    assert_eq!(revisions[0]["actor"], "agent");
    assert_eq!(revisions[0]["entry"], b);
    assert_eq!(revisions[1]["entry"], a);
    assert_eq!(report(&db, "2026-02")["seconds"], 30);
    let history = call(
        &db,
        "GET /entries",
        json!({"month":"2026-02","limit":"1","offset":"1"}),
        NOW,
    )
    .unwrap();
    assert_eq!(history[0]["cancelled"], true);
    manual(&db, t, t + 30).unwrap();
}

#[test]
fn minute_rounding_and_no_price_leaks() {
    let db = db();
    let t = month("2026-03").0;
    for (i, seconds) in [1, 30, 30, 59, 60, 61].iter().enumerate() {
        let start = t + i as i64 * 100;
        manual(&db, start, start + seconds).unwrap();
    }
    let r = report(&db, "2026-03");
    assert_eq!(r["seconds"], 241);
    assert_eq!(r["minutes"], 7);
    assert_eq!(r["amount"], 14000);
    assert_eq!(r["rows"][5]["minutes"], 2);
    let hidden = call(
        &db,
        "GET /reports/monthly",
        json!({"month":"2026-03","prices":"false","customer_id":"1"}),
        NOW,
    )
    .unwrap();
    assert!(!hidden.to_string().contains("\"amount\""));
    assert!(!hidden.to_string().contains("\"rate\""));
    let summary = call(
        &db,
        "GET /reports/monthly",
        json!({"month":"2026-03","summary":true}),
        NOW,
    )
    .unwrap();
    assert_eq!(summary["amount"], r["amount"]);
    assert!(summary.get("rows").is_none());
}

#[test]
fn historical_rate_and_rounding_each_line_to_cents() {
    let db = db();
    let t = month("2026-04").0;
    call(&db, "PATCH /customers/1", json!({"rate":60030}), t + 60).unwrap();
    manual(&db, t, t + 60).unwrap();
    manual(&db, t + 60, t + 120).unwrap();
    manual(&db, t + 120, t + 180).unwrap();
    let r = report(&db, "2026-04");
    assert_eq!(r["rows"][0]["rate"], 120000);
    assert_eq!(r["rows"][1]["amount"], 1001);
    assert_eq!(r["amount"], 4002);
}

#[test]
fn split_month_elapsed_seconds_dst_and_leap_year() {
    let db = db();
    for (name, hours) in [
        ("2024-02", 696),
        ("2026-02", 672),
        ("2026-03", 743),
        ("2026-10", 745),
    ] {
        let (start, end) = month(name);
        assert_eq!(end - start, hours * 3600);
    }
    let boundary = month("2026-01").0;
    assert_eq!(boundary, month("2025-12").1);
    assert_eq!(
        boundary,
        chrono::DateTime::parse_from_rfc3339("2025-12-31T23:00:00Z")
            .unwrap()
            .timestamp()
    );
    manual(&db, boundary - 30, boundary + 30).unwrap();
    for name in ["2025-12", "2026-01"] {
        let r = report(&db, name);
        assert_eq!(r["seconds"], 30);
        assert_eq!(r["minutes"], 1);
        assert_eq!(r["amount"], 2000);
    }
    assert_eq!(
        call(&db, "GET /entries", json!({}), NOW)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        call(&db, "GET /reports/monthly", json!({"month":"2026-13"}), NOW)
            .unwrap_err()
            .status,
        422
    );
}

#[test]
fn moving_an_entry_uses_target_rate_and_retains_original() {
    let db = db();
    let t = month("2026-05").0;
    call(&db, "PATCH /customers/2", json!({"rate":90000}), t).unwrap();
    let before = manual(&db, t, t + 30).unwrap();
    let moved = call(
        &db,
        "PATCH /entries/1",
        json!({"version":1,"customer_id":2}),
        NOW,
    )
    .unwrap();
    assert_eq!(moved["rate"], 90000);
    assert_eq!(report(&db, "2026-05")["amount"], 0);
    let new_report = call(
        &db,
        "GET /reports/monthly",
        json!({"month":"2026-05","customer_id":2}),
        NOW,
    )
    .unwrap();
    assert_eq!(new_report["amount"], 1500);
    assert_eq!(
        call(&db, "GET /entries/1/revisions", json!({}), NOW).unwrap()[0]["entry"],
        before
    );
}

#[test]
fn dashboard_with_one_hundred_thousand_records() {
    let db = db();
    let t = month("2026-05").0;
    db.execute(
        "WITH RECURSIVE seq(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM seq WHERE i<99999)
        INSERT INTO work_entries(customer_id,started_at,ended_at,note,rate)
        SELECT 1, ?1+2*i, ?1+2*i+1, 'Práce', 60000 FROM seq",
        [t],
    )
    .unwrap();
    let started = std::time::Instant::now();
    let summary = call(
        &db,
        "GET /reports/monthly",
        json!({"month":"2026-05","summary":"true"}),
        NOW,
    )
    .unwrap();
    eprintln!("100k summary: {:?}", started.elapsed());
    assert_eq!(summary["minutes"], 100000);
    assert_eq!(summary["amount"], 100000000);
    assert_eq!(
        call(&db, "GET /entries", json!({}), NOW)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        100
    );
}
