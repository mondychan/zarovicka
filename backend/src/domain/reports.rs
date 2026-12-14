use super::*;
use chrono::{Duration, Months, NaiveDate};
use chrono_tz::Tz;

// In some zones the clock skips midnight or repeats it. Use the first real
// instant of the local month in both cases.
fn boundary(date: NaiveDate, zone: Tz) -> Result<i64> {
    let midnight = date.and_hms_opt(0, 0, 0).ok_or_else(Error::internal)?;
    (0..=1440)
        .find_map(|minute| {
            (midnight + Duration::minutes(minute))
                .and_local_timezone(zone)
                .earliest()
        })
        .map(|dt| dt.timestamp())
        .ok_or_else(|| invalid("Nelze určit začátek měsíce."))
}

pub(super) fn bounds(month: &Value, zone: &str) -> Result<(i64, i64)> {
    let month_error = || invalid("Měsíc zadejte ve formátu RRRR-MM.");
    let m = month
        .as_str()
        .filter(|s| s.len() == 7 && s.as_bytes()[4] == b'-')
        .ok_or_else(month_error)?;
    let date =
        NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").map_err(|_| month_error())?;
    let next = date
        .checked_add_months(Months::new(1))
        .ok_or_else(month_error)?;
    let zone = zone
        .parse::<Tz>()
        .map_err(|_| invalid("Neznámé časové pásmo."))?;
    Ok((boundary(date, zone)?, boundary(next, zone)?))
}

fn flag(input: &Value, key: &str, default: bool) -> Result<bool> {
    match input.get(key) {
        None => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(v) if v == "true" => Ok(true),
        Some(v) if v == "false" => Ok(false),
        _ => Err(invalid("Očekávána hodnota true nebo false.")),
    }
}

pub(super) fn monthly(db: &Connection, input: &Value, now: i64) -> Result<Value> {
    let settings = settings(db)?;
    let (from, until) = bounds(&input["month"], &settings.timezone)?;
    let prices = flag(input, "prices", true)?;
    let summary = flag(input, "summary", false)?;
    let cid = query_number(input, "customer_id")?;
    let mut customer = json!(cid.map(|id| customer(db, id)).transpose()?);
    if !prices && let Some(obj) = customer.as_object_mut() {
        obj.remove("rate");
    }
    let mut seconds = 0i64;
    let mut minutes = 0i64;
    let mut amount = 0i64;
    let mut incomplete = false;
    let mut rows = Vec::new();
    let filter = if cid.is_some() {
        " AND w.customer_id=?3"
    } else {
        ""
    };
    let mut query = db.prepare(&format!(
        "{} WHERE w.cancelled=0 AND (w.ended_at>?1 OR w.ended_at IS NULL)
        AND w.started_at<?2{filter} ORDER BY w.started_at, w.id",
        entries::SELECT
    ))?;
    let mut matches = if let Some(cid) = cid {
        query.query([from, until, cid])?
    } else {
        query.query([from, until])?
    };
    while let Some(item) = matches.next()? {
        let Some(end) = item.get::<_, Option<i64>>(4)? else {
            incomplete |= now >= from;
            continue;
        };
        let start = item.get::<_, i64>(3)?.max(from);
        let end = end.min(until);
        let elapsed = end - start;
        let billed = (elapsed + 59) / 60;
        let rate: i64 = item.get(6)?;
        // Both rate and amount are groschen. Round each row independently.
        let price = (billed * rate + 30) / 60;
        seconds += elapsed;
        minutes += billed;
        amount = amount
            .checked_add(price)
            .ok_or_else(|| invalid("Příliš vysoký součet."))?;
        if !summary {
            let mut entry = entries::row(item)?;
            entry.start = start;
            entry.end = Some(end);
            let mut row = json!(entry);
            row["seconds"] = json!(elapsed);
            row["minutes"] = json!(billed);
            if prices {
                row["amount"] = json!(price);
            } else {
                row.as_object_mut()
                    .ok_or_else(Error::internal)?
                    .remove("rate");
            }
            rows.push(row);
        }
    }
    let mut report = json!({
        "month":input["month"], "settings":settings, "customer":customer,
        "seconds":seconds, "minutes":minutes,"incomplete":incomplete
    });
    if prices {
        report["amount"] = json!(amount);
    }
    if !summary {
        report["rows"] = Value::Array(rows);
    }
    Ok(report)
}
