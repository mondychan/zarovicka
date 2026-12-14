//! Work log and billing. The caller owns the transaction and supplies UTC seconds.
use crate::Error;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

mod entries;
mod reports;
#[cfg(test)]
mod tests;

pub const SCHEMA: &str = include_str!("../migrations/001.sql");
type Result<T> = std::result::Result<T, Error>;

fn error(status: u16, message: &str) -> Error {
    Error {
        status,
        message: message.into(),
    }
}
fn invalid(message: &str) -> Error {
    error(422, message)
}
fn conflict(message: &str) -> Error {
    error(409, message)
}
fn parse_id(s: &str) -> Result<i64> {
    s.parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| invalid("Neplatný identifikátor."))
}
fn query_number(input: &Value, key: &str) -> Result<Option<i64>> {
    input
        .get(key)
        .map(|v| {
            v.as_i64()
                .or_else(|| v.as_str()?.parse().ok())
                .ok_or_else(|| invalid("Neplatný číselný parametr."))
        })
        .transpose()
}
fn decode<T: serde::de::DeserializeOwned>(input: Value) -> Result<T> {
    serde_json::from_value(input).map_err(|_| invalid("Chybějící údaj nebo nesprávný formát."))
}
fn merge(mut base: Value, patch: &Value) -> Result<Value> {
    for (key, value) in patch
        .as_object()
        .ok_or_else(|| invalid("Očekáván objekt JSON."))?
    {
        base[key] = value.clone();
    }
    Ok(base)
}
fn valid_text(text: &str, max: usize) -> bool {
    !text.contains('\0') && text.chars().count() <= max
}
fn check_party(name: &str, ico: &str, address: &str) -> Result<()> {
    if name.trim().is_empty()
        || !valid_text(name, 200)
        || !valid_text(ico, 32)
        || !valid_text(address, 500)
    {
        return Err(invalid("Zkontrolujte název, IČO a adresu."));
    }
    Ok(())
}
fn check_rate(rate: i64) -> Result<()> {
    if !(0..=1_000_000_000).contains(&rate) {
        return Err(invalid("Hodinová sazba musí být od 0 do 10 000 000 Kč."));
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Settings {
    name: String,
    ico: String,
    address: String,
    timezone: String,
    last_customer_id: Option<i64>,
}
fn settings(db: &Connection) -> Result<Settings> {
    Ok(db.query_row(
        "SELECT name, ico, address, timezone, last_customer_id FROM settings WHERE id=1",
        [],
        |r| {
            Ok(Settings {
                name: r.get(0)?,
                ico: r.get(1)?,
                address: r.get(2)?,
                timezone: r.get(3)?,
                last_customer_id: r.get(4)?,
            })
        },
    )?)
}
fn update_settings(db: &Connection, input: &Value) -> Result<Value> {
    let mut s: Settings = decode(merge(json!(settings(db)?), input)?)?;
    s.name = s.name.trim().into();
    check_party(&s.name, &s.ico, &s.address)?;
    s.timezone
        .parse::<chrono_tz::Tz>()
        .map_err(|_| invalid("Neznámé časové pásmo."))?;
    if let Some(id) = s.last_customer_id {
        active_customer(db, id)?;
    }
    db.execute(
        "UPDATE settings SET name=?, ico=?, address=?, timezone=?, last_customer_id=? WHERE id=1",
        params![s.name, s.ico, s.address, s.timezone, s.last_customer_id],
    )?;
    Ok(json!(s))
}

#[derive(Serialize, Deserialize)]
struct Customer {
    #[serde(default)]
    id: i64,
    name: String,
    #[serde(default)]
    ico: String,
    #[serde(default)]
    address: String,
    rate: i64,
    #[serde(default)]
    archived: bool,
}
const CUSTOMERS: &str = "SELECT c.id, c.name, c.ico, c.address, c.archived,
    (SELECT rate FROM customer_rates WHERE customer_id=c.id ORDER BY applied_at DESC, id DESC LIMIT 1)
    FROM customers c";
fn customer_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Customer> {
    Ok(Customer {
        id: r.get(0)?,
        name: r.get(1)?,
        ico: r.get(2)?,
        address: r.get(3)?,
        archived: r.get(4)?,
        rate: r.get(5)?,
    })
}
fn customer(db: &Connection, id: i64) -> Result<Customer> {
    db.query_row(&format!("{CUSTOMERS} WHERE c.id=?"), [id], customer_row)
        .optional()?
        .ok_or_else(|| error(404, "Odběratel nenalezen."))
}
fn active_customer(db: &Connection, id: i64) -> Result<Customer> {
    let c = customer(db, id)?;
    if c.archived {
        return Err(conflict("Nejdřív obnovte archivovaného odběratele."));
    }
    Ok(c)
}
fn customers(db: &Connection) -> Result<Value> {
    let mut query = db.prepare(&format!(
        "{CUSTOMERS} ORDER BY c.archived, c.name COLLATE NOCASE, c.id"
    ))?;
    let rows = query
        .query_map([], customer_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!(rows))
}
fn save_customer(db: &Connection, id: Option<i64>, input: &Value, now: i64) -> Result<Value> {
    let prev = id.map(|id| customer(db, id)).transpose()?;
    let mut c: Customer = decode(merge(prev.as_ref().map_or(json!({}), |c| json!(c)), input)?)?;
    c.name = c.name.trim().into();
    check_party(&c.name, &c.ico, &c.address)?;
    check_rate(c.rate)?;
    c.id = if let Some(id) = id {
        if c.archived {
            if db.query_row(
                "SELECT EXISTS(SELECT 1 FROM work_entries WHERE customer_id=? AND ended_at IS NULL)",
                [id], |r| r.get::<_, bool>(0),
            )? {
                return Err(conflict("Před archivací ukončete měření."));
            }
            db.execute(
                "UPDATE settings SET last_customer_id=NULL WHERE last_customer_id=?",
                [id],
            )?;
        }
        db.execute(
            "UPDATE customers SET name=?, ico=?, address=?, archived=? WHERE id=?",
            params![c.name, c.ico, c.address, c.archived, id],
        )?;
        id
    } else {
        if c.archived {
            return Err(invalid("Nový odběratel musí být aktivní."));
        }
        db.execute(
            "INSERT INTO customers(name,ico,address) VALUES(?,?,?)",
            params![c.name, c.ico, c.address],
        )?;
        db.last_insert_rowid()
    };
    if prev.is_none_or(|old| old.rate != c.rate) {
        db.execute(
            "INSERT INTO customer_rates(customer_id,applied_at,rate) VALUES(?,?,?)",
            params![c.id, now, c.rate],
        )?;
    }
    Ok(json!(c))
}

pub fn handle(
    db: &Connection,
    actor: &str,
    method: &str,
    path: &str,
    input: &Value,
    now: i64,
) -> Result<Value> {
    let parts: Vec<_> = path.split('/').collect();
    match (method, parts.as_slice()) {
        ("GET", ["", "settings"]) => Ok(json!(settings(db)?)),
        ("PATCH", ["", "settings"]) => update_settings(db, input),
        ("GET", ["", "customers"]) => customers(db),
        ("POST", ["", "customers"]) => save_customer(db, None, input, now),
        ("PATCH", ["", "customers", id]) => save_customer(db, Some(parse_id(id)?), input, now),
        ("GET", ["", "timers"]) => entries::timers(db),
        ("POST", ["", "timers"]) => entries::create(db, input, now, true),
        ("PATCH", ["", "timers", id]) => {
            entries::update(db, actor, parse_id(id)?, input, now, entries::Action::Note)
        }
        ("POST", ["", "timers", id, "stop"]) => {
            entries::update(db, actor, parse_id(id)?, input, now, entries::Action::Stop)
        }
        ("GET", ["", "entries"]) => entries::history(db, input),
        ("POST", ["", "entries"]) => entries::create(db, input, now, false),
        ("PATCH", ["", "entries", id]) => {
            entries::update(db, actor, parse_id(id)?, input, now, entries::Action::Edit)
        }
        ("POST", ["", "entries", id, "cancel"]) => entries::update(
            db,
            actor,
            parse_id(id)?,
            input,
            now,
            entries::Action::Cancel,
        ),
        ("GET", ["", "entries", id, "revisions"]) => entries::revisions(db, parse_id(id)?),
        ("GET", ["", "reports", "monthly"]) => reports::monthly(db, input, now),
        _ => Err(error(404, "Neznámá operace.")),
    }
}
