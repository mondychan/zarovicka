use serde_json::{Value, json};
const OPS: &[(&str, &str, &str, &str)] = &[
    ("GET", "/customers", "read", "listCustomers"),
    ("GET", "/timers", "read", "listTimers"),
    ("POST", "/timers", "write", "startTimer"),
    ("PATCH", "/timers/{id}", "write", "updateNote"),
    ("POST", "/timers/{id}/stop", "write", "stopTimer"),
    ("GET", "/entries", "read", "listEntries"),
    ("POST", "/entries", "write", "createEntry"),
    ("PATCH", "/entries/{id}", "correct", "editEntry"),
    ("POST", "/entries/{id}/cancel", "correct", "cancelEntry"),
    ("GET", "/entries/{id}/revisions", "read", "listRevisions"),
    ("GET", "/reports/monthly", "read", "monthlyReport"),
    ("GET", "/reports/monthly.pdf", "read", "monthlyPdf"),
    ("GET", "/reports/monthly.csv", "read", "monthlyCsv"),
];

pub fn scope(method: &str, path: &str) -> Option<&'static str> {
    OPS.iter()
        .find(|(m, p, _, _)| {
            *m == method
                && p.split('/').count() == path.split('/').count()
                && p.split('/')
                    .zip(path.split('/'))
                    .all(|(a, b)| a == b || (a == "{id}" && b.parse::<u64>().is_ok()))
        })
        .map(|op| op.2)
}

pub fn document() -> Value {
    let mut paths = json!({});
    for &(method, path, scope, name) in OPS {
        let mut params = Vec::new();
        if path.contains("{id}") {
            params
                .push(json!({"name":"id","in":"path","required":true,"schema":{"type":"integer"}}));
        }
        let mut op = json!({"operationId":name,"summary":format!("{name} ({scope})"),"x-scope":scope,
            "responses":{"200":{"description":"OK"},"default":{"description":"Chyba JSON v poli error"}}});
        if method != "GET" {
            params.push(json!({"name":"Idempotency-Key","in":"header","schema":{"type":"string","maxLength":128}}));
            let required = match name {
                "startTimer" => vec!["customer_id"],
                "updateNote" => vec!["note"],
                "editEntry" | "cancelEntry" => vec!["version"],
                "createEntry" => vec!["customer_id", "start", "end"],
                _ => vec![],
            };
            let mut props = json!({});
            for k in match name {
                "startTimer" => vec!["customer_id", "note"],
                "updateNote" | "stopTimer" => vec!["note"],
                "cancelEntry" => vec!["version"],
                "editEntry" => vec!["version", "customer_id", "note", "start", "end", "rate"],
                _ => vec!["customer_id", "note", "start", "end", "rate"],
            } {
                props[k] = json!({"type":if k=="note"{"string"}else{"integer"}});
            }
            op["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":{"type":"object","properties":props,"required":required}}}});
        } else if path.starts_with("/reports/") || name == "listEntries" {
            let export = path.contains('.');
            for k in if name == "listEntries" {
                vec!["month", "customer_id", "q", "limit", "offset"]
            } else {
                vec!["month", "customer_id", "prices"]
            } {
                let ty = match k {
                    "month" | "q" => "string",
                    "prices" => "boolean",
                    _ => "integer",
                };
                params.push(json!({"name":k,"in":"query","required":(k=="month"&&name!="listEntries")||(export&&k=="customer_id"),"schema":{"type":ty}}));
            }
            if export {
                let mime = if path.ends_with(".pdf") {
                    "application/pdf"
                } else {
                    "text/csv"
                };
                op["responses"]["200"]["content"] =
                    json!({(mime):{"schema":{"type":"string","format":"binary"}}});
            }
        }
        op["parameters"] = json!(params);
        paths[path][method.to_ascii_lowercase()] = op;
    }
    json!({"openapi":"3.1.0","info":{"title":"zarovicka","version":env!("CARGO_PKG_VERSION"),"description":"Čas v UTC sekundách, peníze v haléřích včetně DPH. Práva read, write a correct jsou samostatná."},
        "servers":[{"url":"/api/v1"}],"security":[{"bearer":[]}],"components":{"securitySchemes":{"bearer":{"type":"http","scheme":"bearer"}}},"paths":paths})
}
#[test]
fn permissions() {
    assert_eq!(scope("GET", "/keys"), None);
    assert_eq!(scope("POST", "/customers"), None);
    assert_eq!(scope("PATCH", "/entries/5"), Some("correct"));
    assert_eq!(scope("POST", "/timers/2/stop"), Some("write"));
    assert!(document()["paths"]["/customers"]["get"].is_object());
}
