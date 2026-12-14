use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use printpdf::{Color, Mm, PdfDocument, Rgb};
use serde_json::Value;
use zarovicka::Error;

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn n(v: &Value) -> i64 {
    v.as_i64().unwrap_or_default()
}
fn cash(v: &Value) -> String {
    format!("{},{:02}", n(v) / 100, n(v) % 100)
}
fn elapsed(row: &Value) -> String {
    let s = n(&row["seconds"]);
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}
fn zone(v: &Value) -> Tz {
    text(&v["settings"]["timezone"])
        .parse()
        .unwrap_or(chrono_tz::Europe::Prague)
}
fn local(v: &Value, t: Tz) -> String {
    DateTime::from_timestamp(n(v), 0)
        .unwrap_or_default()
        .with_timezone(&t)
        .format("%d.%m.%Y %H:%M:%S")
        .to_string()
}
fn party(v: &Value) -> String {
    let mut s = text(&v["name"]).to_owned();
    if !text(&v["ico"]).is_empty() {
        s.push_str(&format!(", IČO {}", text(&v["ico"])))
    }
    if !text(&v["address"]).is_empty() {
        s.push_str(", ");
        s.push_str(text(&v["address"]))
    }
    s
}
fn line(out: &mut String, fields: Vec<String>) {
    for (i, s) in fields.into_iter().enumerate() {
        if i != 0 {
            out.push(';')
        }
        out.push('"');
        if s.trim_start().starts_with(['=', '+', '-', '@']) {
            out.push('\'')
        }
        out.push_str(&s.replace('"', "\"\""));
        out.push('"');
    }
    out.push_str("\r\n");
}
fn csv(v: &Value) -> Vec<u8> {
    let mut out = String::from("\u{feff}");
    let t = zone(v);
    let prices = v.get("amount").is_some();
    let mut head: Vec<String> = [
        "Měsíc",
        "Dodavatel",
        "Odběratel",
        "Začátek",
        "Konec",
        "Trvání",
        "Minuty",
        "Poznámka",
    ]
    .map(String::from)
    .into();
    if prices {
        head.extend(["Kč/h vč. DPH".to_owned(), "Kč vč. DPH".to_owned()])
    }
    line(&mut out, head);
    for r in v["rows"].as_array().into_iter().flatten() {
        let mut cells = vec![
            text(&v["month"]).into(),
            party(&v["settings"]),
            party(&v["customer"]),
            local(&r["start"], t),
            local(&r["end"], t),
            elapsed(r),
            r["minutes"].to_string(),
            text(&r["note"]).into(),
        ];
        if prices {
            cells.extend([cash(&r["rate"]), cash(&r["amount"])])
        }
        line(&mut out, cells);
    }
    let mut totals = vec![
        text(&v["month"]).into(),
        party(&v["settings"]),
        party(&v["customer"]),
        "Celkem".into(),
        "".into(),
        elapsed(v),
        v["minutes"].to_string(),
        "".into(),
    ];
    if prices {
        totals.extend(["".to_owned(), cash(&v["amount"])])
    }
    line(&mut out, totals);
    out.into_bytes()
}
fn wrap(s: &str, font: &ttf_parser::Face<'_>, size: f32, width: f32) -> Vec<String> {
    let mut lines = vec![];
    let mut buf = String::new();
    let mut used = 0.;
    for c in s.replace('\r', "").chars() {
        let w = font
            .glyph_index(c)
            .and_then(|g| font.glyph_hor_advance(g))
            .unwrap_or(font.units_per_em()) as f32
            / font.units_per_em() as f32
            * size
            * 25.4
            / 72.;
        if used + w > width || c == '\n' {
            lines.push(std::mem::take(&mut buf));
            used = 0.;
        }
        if c != '\n' {
            buf.push(c);
            used += w
        }
    }
    lines.push(buf);
    lines
}
const BOTTOM: f32 = 22.;
const CONTINUATION_TOP: f32 = 252.;
fn needs_new_page(y: f32, note_lines: usize) -> bool {
    // Keep the time and the note together unless the note itself spans pages.
    let last_line_offset = (note_lines as f32 * 6.).min(CONTINUATION_TOP - BOTTOM - 1.);
    y - last_line_offset <= BOTTOM
}
fn pdf(v: &Value) -> Result<Vec<u8>, Error> {
    let t = zone(v);
    let prices = v.get("amount").is_some();
    let bytes = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf")?;
    let face = ttf_parser::Face::parse(&bytes, 0).map_err(|_| Error::internal())?;
    let (doc, mut page, mut layer) = PdfDocument::new("Výkaz práce", Mm(210.), Mm(297.), "Výkaz");
    let font = doc
        .add_external_font(bytes.as_slice())
        .map_err(|_| Error::internal())?;
    let mut rows: Vec<(f32, Vec<(f32, String)>)> = Vec::new();
    for (k, label) in [("settings", "Dodavatel"), ("customer", "Odběratel")] {
        for (i, s) in wrap(&party(&v[k]), &face, 9., 150.).into_iter().enumerate() {
            rows.push((
                9.,
                vec![
                    (15., if i == 0 { label.into() } else { String::new() }),
                    (44., s),
                ],
            ));
        }
    }
    rows.push((9., vec![]));
    let header = || {
        let mut h = vec![
            (15., "Začátek".into()),
            (54., "Konec".into()),
            (93., "Trvání".into()),
            (115., "Minuty".into()),
        ];
        if prices {
            h.extend([(135., "Kč/h".into()), (164., "Kč vč. DPH".into())])
        }
        h
    };
    rows.push((8., header()));
    let mut tasks = std::collections::VecDeque::new();
    for r in v["rows"].as_array().into_iter().flatten() {
        let mut cells = vec![
            (15., local(&r["start"], t)),
            (54., local(&r["end"], t)),
            (93., elapsed(r)),
            (115., r["minutes"].to_string()),
        ];
        if prices {
            cells.extend([(135., cash(&r["rate"])), (164., cash(&r["amount"]))])
        }
        let notes = wrap(text(&r["note"]), &face, 9., 174.);
        tasks.push_back((rows.len(), notes.len()));
        rows.push((8., cells));
        for note in notes {
            rows.push((9., vec![(18., note)]))
        }
        rows.push((4., vec![]));
    }
    let mut total = format!("Celkem    {}     /     {} min", elapsed(v), v["minutes"]);
    if prices {
        total.push_str(&format!("     /     {} Kč včetně DPH", cash(&v["amount"])))
    }
    rows.push((11., vec![(15., total)]));
    let mut i = 0;
    let mut number = 1;
    while i < rows.len() {
        if number > 1 {
            (page, layer) = doc.add_page(Mm(210.), Mm(297.), "Výkaz")
        }
        let l = doc.get_page(page).get_layer(layer);
        let draw = |s: &str, size: f32, x: f32, y: f32| l.use_text(s, size, Mm(x), Mm(y), &font);
        l.set_fill_color(Color::Rgb(Rgb::new(0.08, 0.16, 0.24, None)));
        draw(
            &format!("Výkaz práce   /   {}", text(&v["month"])),
            18.,
            15.,
            273.,
        );
        draw(
            &format!(
                "Vystaveno {}",
                Utc::now().with_timezone(&t).format("%d.%m.%Y")
            ),
            9.,
            151.,
            274.,
        );
        draw(&format!("zarovicka     /     {t}"), 8., 15., 12.);
        draw(&format!("Strana {number}"), 8., 170., 12.);
        let mut y = 259.;
        if number > 1 {
            for (x, s) in header() {
                draw(&s, 8., x, y)
            }
            y = CONTINUATION_TOP;
        }
        while i < rows.len() && y > BOTTOM {
            if let Some(&(start, lines)) = tasks.front()
                && i == start
            {
                if needs_new_page(y, lines) {
                    break;
                }
                tasks.pop_front();
            }
            let (size, cells) = &rows[i];
            let accent = *size == 11. || cells.first().is_some_and(|(_, s)| s == "Začátek");
            let rgb = if accent {
                (0., 0.38, 0.31)
            } else {
                (0.10, 0.15, 0.22)
            };
            l.set_fill_color(Color::Rgb(Rgb::new(rgb.0, rgb.1, rgb.2, None)));
            for (x, s) in cells {
                draw(s, *size, *x, y)
            }
            y -= if cells.is_empty() { 3. } else { 6. };
            i += 1;
        }
        number += 1;
    }
    doc.save_to_bytes().map_err(|_| Error::internal())
}
pub fn download(v: &Value, is_pdf: bool) -> Result<Response, Error> {
    if v["incomplete"] == true {
        return Err(Error::new(409, "Před stažením výkazu ukončete měření."));
    }
    if !v["customer"].is_object() {
        return Err(Error::new(422, "Vyberte odběratele."));
    }
    let (kind, ext, data) = if is_pdf {
        ("application/pdf", "pdf", pdf(v)?)
    } else {
        ("text/csv; charset=utf-8", "csv", csv(v))
    };
    let name = format!(
        "attachment; filename=\"vykaz-{}-{}.{ext}\"",
        text(&v["month"]),
        n(&v["customer"]["id"])
    );
    Ok((
        [
            ("content-type", kind.to_owned()),
            ("content-disposition", name),
        ],
        data,
    )
        .into_response())
}
#[test]
fn page_break_before_task() {
    assert!(needs_new_page(28., 1));
    assert!(!needs_new_page(29., 1));
    assert!(needs_new_page(40., 3));
    assert!(!needs_new_page(CONTINUATION_TOP, 1000));
}
#[test]
fn export_test() {
    let mut data = serde_json::json!({"settings":{"name":"Řehoř"},"customer":{"name":"Žluťoučký"},"month":"2026-12","seconds":30,"minutes":1,"rows":[{"start":1,"end":31,"seconds":30,"minutes":1,"note":"=test;\"\""}]});
    let out = String::from_utf8(csv(&data)).unwrap();
    assert!(out.contains("'=test") && !out.contains("DPH"));
    data["rows"][0]["note"] = serde_json::json!("ěščřžýáíé".repeat(600));
    assert!(pdf(&data).unwrap().starts_with(b"%PDF"));
}
