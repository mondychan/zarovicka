use crate::{lock, random, report, spec};
use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri},
    middleware,
    response::{
        IntoResponse, Response, Sse,
        sse::{Event, KeepAlive},
    },
    routing::{any, get},
};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    convert::Infallible,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio::sync::broadcast;
use zarovicka::{
    Error, domain,
    vault::{self, Unlocked},
};
use zeroize::Zeroizing;

#[derive(rust_embed::RustEmbed)]
#[folder = "../frontend/dist/"]
struct Assets;
type Result<T> = std::result::Result<T, Error>;
type App = Arc<Server>;
struct Server {
    dir: PathBuf,
    state: Mutex<Sessions>,
    changes: broadcast::Sender<()>,
}
#[derive(Default)]
struct Sessions {
    users: HashMap<String, (Instant, Unlocked)>,
    attempts: Vec<Instant>,
}
impl Sessions {
    fn expire(&mut self) {
        self.users
            .retain(|_, (t, _)| t.elapsed() < Duration::from_secs(1800));
        self.attempts
            .retain(|t| t.elapsed() < Duration::from_secs(60));
    }
}
fn denied() -> Error {
    Error::new(401, "Odemkněte úložiště.")
}
fn forbidden() -> Error {
    Error::new(403, "Nedostatečné oprávnění.")
}
fn invalid() -> Error {
    Error::new(422, "Zkontrolujte zadané údaje.")
}
fn header<'a>(h: &'a HeaderMap, k: &str) -> &'a str {
    h.get(k).and_then(|v| v.to_str().ok()).unwrap_or_default()
}
fn sid(h: &HeaderMap) -> String {
    header(h, "cookie")
        .split(';')
        .find_map(|v| v.trim().strip_prefix("__Host-zarovicka="))
        .unwrap_or_default()
        .to_owned()
}
fn ok() -> Response {
    Json(json!({"ok":true})).into_response()
}
fn error(e: Error) -> Response {
    (
        StatusCode::from_u16(e.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        Json(json!({"error":e.message})),
    )
        .into_response()
}
fn cookie(token: &str) -> Response {
    let mut r = ok();
    let expiry = if token.is_empty() { "; Max-Age=0" } else { "" };
    let s = format!("__Host-zarovicka={token}; Path=/; Secure; HttpOnly; SameSite=Strict{expiry}");
    r.headers_mut().insert("set-cookie", s.parse().unwrap());
    r
}
pub async fn serve(dir: PathBuf) -> Result<()> {
    let state = Arc::new(Server {
        dir,
        state: Mutex::default(),
        changes: broadcast::channel(32).0,
    });
    let expiry = state.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(10)).await;
            if let Ok(mut users) = expiry.state.try_lock() {
                users.expire()
            }
        }
    });
    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route(
            "/api/v1/openapi.json",
            get(|| async { Json(spec::document()) }),
        )
        .route("/api/v1/events", get(events))
        .route("/api/v1/{*path}", any(request))
        .fallback(get(|uri: Uri| async move {
            let path = uri.path().trim_start_matches('/');
            let path = if path.is_empty() { "index.html" } else { path };
            if let Some(file) = Assets::get(path) {
                (
                    [(
                        "content-type",
                        mime_guess::from_path(path)
                            .first_or_octet_stream()
                            .to_string(),
                    )],
                    file.data.into_owned(),
                )
                    .into_response()
            } else {
                StatusCode::NOT_FOUND.into_response()
            }
        }))
        .layer(axum::extract::DefaultBodyLimit::max(65536))
        .layer(tower_http::compression::CompressionLayer::new())
        .layer(tower_http::limit::RequestBodyLimitLayer::new(65536))
        .layer(middleware::from_fn(security))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(
        std::env::var("ZAROVICKA_BIND").unwrap_or_else(|_| "127.0.0.1:8080".into()),
    )
    .await?;
    axum::serve(listener, app).await?;
    Ok(())
}
async fn security(req: axum::extract::Request, next: middleware::Next) -> Response {
    let h = req.headers();
    let host = header(h, "host");
    let origin = header(h, "origin");
    let allowed = std::env::var("ZAROVICKA_ORIGIN").ok();
    if req.uri().path().starts_with("/api/") {
        let expected = allowed.unwrap_or_else(|| {
            if host.starts_with("localhost:") || host.starts_with("127.0.0.1:") {
                format!("http://{host}")
            } else {
                format!("https://{host}")
            }
        });
        if (!origin.is_empty() && origin != expected)
            || header(h, "sec-fetch-site") == "cross-site"
            || (req.method() != Method::GET
                && (!header(h, "content-type").starts_with("application/json")
                    || (!h.contains_key("authorization") && header(h, "x-zarovicka") != "1")))
        {
            return error(forbidden());
        }
    }
    let mut resp = next.run(req).await;
    for (name, val) in [
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("x-frame-options", "DENY"),
        (
            "content-security-policy",
            "default-src 'self'; style-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'",
        ),
        ("x-accel-buffering", "no"),
    ] {
        resp.headers_mut().insert(name, val.parse().unwrap());
    }
    resp
}
async fn events(State(app): State<App>, h: HeaderMap) -> Response {
    let id = sid(&h);
    let mut changes = app.changes.subscribe();
    let stream = async_stream::stream! {
        let mut changed=false;
        loop{
            let valid=app.state.lock().is_ok_and(|s|s.users.get(&id).is_some_and(|(t,_)|t.elapsed().as_secs()<1800));
            if !valid{
                yield Ok::<_,Infallible>(Event::default().data("locked"));
                break
            }
            if changed{yield Ok(Event::default().data("change"));}
            changed=tokio::time::timeout(Duration::from_secs(10),changes.recv()).await.is_ok();
        }
    };
    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}
async fn request(
    State(app): State<App>,
    method: Method,
    uri: Uri,
    h: HeaderMap,
    bytes: Bytes,
) -> Response {
    match tokio::task::spawn_blocking(move || process(&app, method.as_str(), &uri, &h, &bytes))
        .await
    {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => error(e),
        Err(_) => error(Error::internal()),
    }
}
fn process(app: &App, m: &str, uri: &Uri, h: &HeaderMap, bytes: &[u8]) -> Result<Response> {
    let path = uri.path().strip_prefix("/api/v1").ok_or_else(invalid)?;
    let mut input: Value = if m == "GET" {
        let query: HashMap<String, String> =
            serde_urlencoded::from_str(uri.query().unwrap_or_default()).map_err(|_| invalid())?;
        json!(query)
    } else if bytes.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(bytes)?
    };
    if !input.is_object() {
        return Err(invalid());
    }
    let root = &app.dir;
    let mut s = app.state.lock().map_err(|_| Error::internal())?;
    let _guard = lock(root)?;
    s.expire();
    let id = sid(h);
    let now = Utc::now().timestamp();
    let web = !h.contains_key("authorization");
    if web {
        match (m,path){
            ("GET","/status")=>return Ok(Json(json!({"initialized":vault::initialized(root)?,"authenticated":s.users.contains_key(&id),"now":now})).into_response()),
            ("POST","/lock")=>{s.users.remove(&id);let _=app.changes.send(());return Ok(cookie(""))},
            ("POST","/setup"|"/unlock")=>{
                if s.attempts.len()>=6{return Err(Error::new(429,"Počkejte minutu a zkuste to znovu."))}
                s.attempts.push(Instant::now());
                let Value::String(password)=input["password"].take() else{return Err(invalid())};
                let password=Zeroizing::new(password);
                if password.len()>1024{return Err(invalid())}
                let v=if path=="/setup"{setup(root,&password,&input,now)?}else{vault::unlock(root,&password)?};
                version(&v.db)?;
                audit(&v.db,now,"web",path)?;
                s.attempts.pop();
                if s.users.len()>=8{s.users.clear()}
                let fresh=random();
                s.users.remove(&id);
                s.users.insert(fresh.clone(),(Instant::now(),v));
                return Ok(cookie(&fresh))
            }
            _=>{}
        }
    }
    let agent;
    let actor;
    let mut can_read = true;
    let v = if web {
        let (t, v) = s.users.get_mut(&id).ok_or_else(denied)?;
        if m == "POST" && path == "/touch" {
            *t = Instant::now();
            return Ok(ok());
        }
        if m != "GET" {
            *t = Instant::now()
        }
        actor = "web".to_owned();
        v as &Unlocked
    } else {
        let token = header(h, "authorization")
            .strip_prefix("Bearer ")
            .ok_or_else(denied)?;
        let (unlocked, key) = vault::by_token(root, token)?;
        version(&unlocked.db)?;
        let scopes: String = unlocked
            .db
            .query_row("SELECT scopes FROM api_keys WHERE id=?", [&key], |r| {
                r.get(0)
            })
            .optional()?
            .ok_or_else(denied)?;
        let scopes: Vec<String> = serde_json::from_str(&scopes)?;
        let scope = spec::scope(m, path).ok_or_else(forbidden)?;
        if !scopes.iter().any(|s| s == scope) {
            return Err(forbidden());
        }
        can_read = scopes.iter().any(|s| s == "read");
        actor = format!("api:{key}");
        agent = unlocked;
        &agent
    };
    if web && (path == "/keys" || path.starts_with("/keys/")) {
        return keys(root, v, m, path, &input, now);
    }
    let download = matches!(path, "/reports/monthly.pdf" | "/reports/monthly.csv");
    let route = if download {
        if m != "GET" || input.get("customer_id").is_none() {
            return Err(invalid());
        }
        input["summary"] = json!(false);
        "/reports/monthly"
    } else {
        path
    };
    let tx = v.db.unchecked_transaction()?;
    let key = header(h, "idempotency-key");
    let dedup = m != "GET" && !key.is_empty();
    let hash = if dedup {
        if key.len() > 128 {
            return Err(invalid());
        }
        let hash = hex::encode(Sha256::digest(serde_json::to_vec(&(m, path, &input))?));
        tx.execute("DELETE FROM requests WHERE at<?", [now - 86400])?;
        if let Some((old, reply)) = tx
            .query_row(
                "SELECT hash,response FROM requests WHERE actor=? AND key=?",
                params![actor, key],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?
        {
            if old != hash {
                return Err(Error::new(409, "Klíč požadavku už byl použit."));
            }
            return Ok(Json(serde_json::from_str::<Value>(&reply)?).into_response());
        }
        hash
    } else {
        String::new()
    };
    let mut out = domain::handle(&tx, &actor, m, route, &input, now)?;
    if !can_read {
        out = json!({"id":out["id"],"version":out["version"]})
    }
    if m != "GET" {
        audit(&tx, now, &actor, &format!("{m} {route}"))?
    }
    if dedup {
        tx.execute(
            "INSERT INTO requests VALUES (?,?,?,?,?)",
            params![actor, key, hash, out.to_string(), now],
        )?;
    }
    tx.commit()?;
    if m != "GET" {
        let _ = app.changes.send(());
    }
    if download {
        drop(_guard);
        drop(s);
        return report::download(&out, path.ends_with(".pdf"));
    }
    Ok(Json(out).into_response())
}
fn version(db: &Connection) -> Result<()> {
    let v: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if v != 1 {
        return Err(Error::new(503, "Nepodporovaná verze databáze."));
    }
    Ok(())
}
fn setup(root: &Path, password: &str, data: &Value, now: i64) -> Result<Unlocked> {
    if vault::initialized(root)? {
        return Err(Error::new(409, "Úložiště již existuje."));
    }
    let setup = root.join(".setup");
    let expected = fs::read(&setup).map_err(|_| denied())?;
    let supplied = Sha256::digest(
        data["token"]
            .as_str()
            .ok_or_else(invalid)?
            .trim()
            .as_bytes(),
    );
    if !bool::from(expected.ct_eq(&supplied)) {
        return Err(Error::new(401, "Neplatný inicializační kód."));
    }
    if password.chars().count() < 12 {
        return Err(Error::new(422, "Heslo musí mít alespoň 12 znaků."));
    }
    let v = vault::create(root, password, |db| {
        db.execute_batch(domain::SCHEMA)?;
        db.execute_batch(include_str!("../migrations/security.sql"))?;
        domain::handle(db, "web", "PATCH", "/settings", &data["settings"], now)?;
        if data["customer"].is_object() {
            domain::handle(db, "web", "POST", "/customers", &data["customer"], now)?;
        }
        Ok(())
    })?;
    let _ = fs::remove_file(setup);
    Ok(v)
}
fn audit(db: &Connection, now: i64, actor: &str, event: &str) -> Result<()> {
    db.execute(
        "INSERT INTO audit_log VALUES(?,?,?)",
        params![now, actor, event],
    )?;
    Ok(())
}
fn keys(
    root: &Path,
    v: &Unlocked,
    m: &str,
    path: &str,
    data: &Value,
    now: i64,
) -> Result<Response> {
    let tx = v.db.unchecked_transaction()?;
    match (m, path) {
        ("GET", "/keys") => {
            let mut stmt = tx.prepare(
                "SELECT id,name,scopes,created_at FROM api_keys ORDER BY created_at DESC",
            )?;
            let rows=stmt.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"scopes":serde_json::from_str::<Value>(&r.get::<_,String>(2)?).unwrap_or_default(),"created_at":r.get::<_,i64>(3)?})))?;
            Ok(Json(rows.collect::<rusqlite::Result<Vec<_>>>()?).into_response())
        }
        ("POST", "/keys") => {
            let name = data["name"]
                .as_str()
                .map(str::trim)
                .filter(|n| !n.is_empty() && n.len() <= 160)
                .ok_or_else(invalid)?;
            let scopes = data["scopes"]
                .as_array()
                .filter(|a| {
                    !a.is_empty()
                        && a.len() <= 3
                        && a.iter()
                            .all(|x| matches!(x.as_str(), Some("read" | "write" | "correct")))
                })
                .ok_or_else(invalid)?;
            let (id, token) = vault::issue(root, v)?;
            let save = || -> Result<()> {
                tx.execute(
                    "INSERT INTO api_keys VALUES(?,?,?,?)",
                    params![id, name, serde_json::to_string(scopes)?, now],
                )?;
                audit(&tx, now, "web", &format!("issue {id}"))?;
                tx.commit()?;
                Ok(())
            };
            if let Err(e) = save() {
                vault::revoke(root, &id)?;
                return Err(e);
            }
            Ok(Json(json!({"id":id,"token":token})).into_response())
        }
        ("DELETE", _) => {
            let id = path.strip_prefix("/keys/").ok_or_else(invalid)?;
            if tx.execute("DELETE FROM api_keys WHERE id=?", [id])? != 1 {
                return Err(Error::new(404, "Klíč neexistuje."));
            }
            audit(&tx, now, "web", &format!("revoke {id}"))?;
            vault::revoke(root, id)?;
            tx.commit()?;
            Ok(ok())
        }
        _ => Err(invalid()),
    }
}
