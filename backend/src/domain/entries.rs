use super::*;

#[derive(Serialize, Deserialize)]
pub(super) struct Entry {
    pub id: i64,
    pub customer_id: i64,
    pub customer_name: String,
    pub start: i64,
    pub end: Option<i64>,
    pub note: String,
    pub rate: i64,
    pub cancelled: bool,
    pub version: i64,
}

pub(super) const SELECT: &str = "SELECT w.id, w.customer_id, c.name, w.started_at, w.ended_at,
    w.note, w.rate, w.cancelled, w.version
    FROM work_entries w JOIN customers c ON c.id=w.customer_id";

pub(super) fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get(0)?,
        customer_id: r.get(1)?,
        customer_name: r.get(2)?,
        start: r.get(3)?,
        end: r.get(4)?,
        note: r.get(5)?,
        rate: r.get(6)?,
        cancelled: r.get(7)?,
        version: r.get(8)?,
    })
}

fn get(db: &Connection, id: i64) -> Result<Entry> {
    db.query_row(&format!("{SELECT} WHERE w.id=?"), [id], row)
        .optional()?
        .ok_or_else(|| error(404, "Záznam nenalezen."))
}

pub(super) fn timers(db: &Connection) -> Result<Value> {
    let mut q = db.prepare(&format!(
        "{SELECT} WHERE w.ended_at IS NULL ORDER BY w.id DESC"
    ))?;
    let timers = q
        .query_map([], row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!(timers))
}

fn rate_at(db: &Connection, customer: &Customer, start: i64) -> Result<i64> {
    // Backfilled jobs predating the first rate use that first rate.
    Ok(db.query_row(
        "SELECT COALESCE(
        (SELECT rate FROM customer_rates WHERE customer_id=?1 AND applied_at<=?2
            ORDER BY applied_at DESC,id DESC LIMIT 1),
        (SELECT rate FROM customer_rates WHERE customer_id=?1
            ORDER BY applied_at,id LIMIT 1))",
        params![customer.id, start],
        |r| r.get(0),
    )?)
}

fn check(db: &Connection, e: &Entry, now: i64) -> Result<()> {
    check_rate(e.rate)?;
    if !valid_text(&e.note, 4000) {
        return Err(invalid("Poznámka může mít nejvýše 4 000 znaků."));
    }
    if e.start < 0 || e.start > now || e.end.is_some_and(|end| end <= e.start || end > now) {
        return Err(invalid(
            "Konec musí být po začátku. Práci nelze zadat do budoucnosti.",
        ));
    }
    // Existing non-cancelled intervals are disjoint. The last interval beginning
    // before this one ends is the only possible collision.
    let collision: bool = db.query_row(
        "SELECT COALESCE((SELECT ended_at IS NULL OR ended_at>? FROM work_entries
         WHERE customer_id=? AND started_at<? AND id<>? AND cancelled=0
         ORDER BY started_at DESC LIMIT 1),0)",
        params![e.start, e.customer_id, e.end.unwrap_or(i64::MAX), e.id],
        |r| r.get(0),
    )?;
    if collision {
        return Err(conflict(
            "Čas se překrývá s jinou prací pro stejného odběratele.",
        ));
    }
    Ok(())
}

pub(super) fn create(db: &Connection, input: &Value, now: i64, timer: bool) -> Result<Value> {
    let cid: i64 = decode(input["customer_id"].clone())?;
    let customer = active_customer(db, cid)?;
    let (start, end) = if timer {
        (now, None)
    } else {
        (
            decode(input["start"].clone())?,
            Some(decode(input["end"].clone())?),
        )
    };
    let rate = if !timer && input.get("rate").is_some() {
        decode(input["rate"].clone())?
    } else {
        rate_at(db, &customer, start)?
    };
    let mut entry = Entry {
        id: 0,
        customer_id: cid,
        customer_name: customer.name,
        start,
        end,
        rate,
        note: decode(input.get("note").cloned().unwrap_or(json!("")))?,
        cancelled: false,
        version: 1,
    };
    check(db, &entry, now)?;
    db.execute(
        "INSERT INTO work_entries(customer_id,started_at,ended_at,note,rate) VALUES(?,?,?,?,?)",
        params![cid, start, end, entry.note, rate],
    )?;
    entry.id = db.last_insert_rowid();
    if timer {
        db.execute("UPDATE settings SET last_customer_id=?", [cid])?;
    }
    Ok(json!(entry))
}

pub(super) enum Action {
    Note,
    Stop,
    Edit,
    Cancel,
}

pub(super) fn update(
    db: &Connection,
    actor: &str,
    id: i64,
    input: &Value,
    now: i64,
    action: Action,
) -> Result<Value> {
    let mut e = get(db, id)?;
    let previous = serde_json::to_string(&e)?;
    let closed = matches!(action, Action::Edit | Action::Cancel);
    if e.cancelled || closed != e.end.is_some() {
        return Err(conflict("Záznam již není v požadovaném stavu."));
    }
    if (closed || input.get("version").is_some()) && input["version"].as_i64() != Some(e.version) {
        return Err(conflict(
            "Záznam byl změněn. Obnovte data a zkuste to znovu.",
        ));
    }
    match action {
        Action::Note => e.note = decode(input["note"].clone())?,
        Action::Stop => {
            if let Some(note) = input.get("note") {
                e.note = decode(note.clone())?;
            }
            e.end = Some(now);
        }
        Action::Cancel => e.cancelled = true,
        Action::Edit => {
            #[derive(Deserialize)]
            struct Correction {
                customer_id: i64,
                start: i64,
                end: i64,
                note: String,
                rate: i64,
            }
            let updated: Correction = decode(merge(json!(e), input)?)?;
            e.rate = updated.rate;
            if e.customer_id != updated.customer_id {
                let target = active_customer(db, updated.customer_id)?;
                if input.get("rate").is_none() {
                    e.rate = rate_at(db, &target, updated.start)?;
                }
                e.customer_id = target.id;
                e.customer_name = target.name;
            }
            e.start = updated.start;
            e.end = Some(updated.end);
            e.note = updated.note;
        }
    }
    if !e.cancelled {
        check(db, &e, now)?;
    }
    if db.execute(
        "UPDATE work_entries SET customer_id=?, started_at=?, ended_at=?, note=?,
        rate=?, cancelled=?, version=version+1 WHERE id=? AND version=?",
        params![
            e.customer_id,
            e.start,
            e.end,
            e.note,
            e.rate,
            e.cancelled,
            id,
            e.version
        ],
    )? != 1
    {
        return Err(conflict("Záznam byl změněn."));
    }
    db.execute(
        "INSERT INTO work_revisions(entry_id,changed_at,actor,previous_entry) VALUES(?,?,?,?)",
        params![id, now, actor, previous],
    )?;
    e.version += 1;
    Ok(json!(e))
}

pub(super) fn revisions(db: &Connection, id: i64) -> Result<Value> {
    get(db, id)?;
    let mut q = db.prepare("SELECT changed_at,actor,previous_entry FROM work_revisions WHERE entry_id=? ORDER BY id DESC")?;
    let mut rows = q.query([id])?;
    let mut result = Vec::new();
    while let Some(r) = rows.next()? {
        let entry: Value = serde_json::from_str(&r.get::<_, String>(2)?)?;
        result.push(json!({"at":r.get::<_,i64>(0)?, "actor":r.get::<_,String>(1)?, "entry":entry}));
    }
    Ok(Value::Array(result))
}

pub(super) fn history(db: &Connection, input: &Value) -> Result<Value> {
    let (from, until) = if let Some(month) = input.get("month") {
        reports::bounds(month, &settings(db)?.timezone)?
    } else {
        (0, i64::MAX)
    };
    let cid = query_number(input, "customer_id")?;
    let limit = query_number(input, "limit")?.unwrap_or(100);
    let mut skip = query_number(input, "offset")?.unwrap_or(0);
    if !(1..=1000).contains(&limit) || skip < 0 {
        return Err(invalid("Limit musí být 1 až 1000 a posun nezáporný."));
    }
    let term = input["q"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let filter = if cid.is_some() {
        " AND w.customer_id=?3"
    } else {
        ""
    };
    let mut q = db.prepare(&format!(
        "{SELECT} WHERE w.ended_at>?1 AND w.started_at<?2{filter}
        ORDER BY w.started_at DESC, w.id DESC"
    ))?;
    let mut rows = if let Some(cid) = cid {
        q.query([from, until, cid])?
    } else {
        q.query([from, until])?
    };
    let mut result = Vec::new();
    while let Some(r) = rows.next()? {
        let e = row(r)?;
        // SQLite NOCASE only handles ASCII. Czech searches must match uppercase diacritics.
        if !term.is_empty()
            && !e.customer_name.to_lowercase().contains(&term)
            && !e.note.to_lowercase().contains(&term)
        {
            continue;
        }
        if skip > 0 {
            skip -= 1;
            continue;
        }
        result.push(e);
        if result.len() == limit as usize {
            break;
        }
    }
    Ok(json!(result))
}
