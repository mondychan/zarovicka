mod api;
mod report;
mod spec;

use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use zarovicka::{Error, vault};
use zeroize::Zeroizing;

fn lock(dir: &Path) -> Result<File, Error> {
    let f = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join(".lock"))?;
    f.lock()?;
    Ok(f)
}
fn random() -> String {
    use rand::RngCore;
    let mut bytes = Zeroizing::new([0u8; 32]);
    rand::rngs::OsRng.fill_bytes(&mut *bytes);
    hex::encode(bytes.as_slice())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{}", e);
        std::process::exit(1)
    }
}
fn run() -> Result<(), Error> {
    let dir = PathBuf::from(env::var_os("ZAROVICKA_DATA").unwrap_or_else(|| "data".into()));
    let cmd = env::args().nth(1).unwrap_or_else(|| "serve".into());
    if cmd == "healthcheck" {
        let mut socket = std::net::TcpStream::connect("127.0.0.1:8080")?;
        socket.write_all(b"GET /health HTTP/1.0\r\nHost: localhost\r\n\r\n")?;
        let mut buf = [0; 12];
        socket.read_exact(&mut buf)?;
        return if buf.ends_with(b" 200") {
            Ok(())
        } else {
            Err(Error::internal())
        };
    }
    fs::create_dir_all(&dir)?;
    let guard = lock(&dir)?;
    match cmd.as_str() {
        "setup-token" => {
            if vault::initialized(&dir)? {
                return Err(Error::new(409, "Úložiště už existuje."));
            }
            let token = random();
            fs::write(dir.join(".setup"), Sha256::digest(token.as_bytes()))?;
            println!("{token}");
        }
        "backup" => vault::backup(&dir, std::io::stdout().lock())?,
        "restore" => {
            let path = env::args()
                .nth(2)
                .ok_or_else(|| Error::new(400, "restore <soubor.backup>"))?;
            let password = Zeroizing::new(
                if env::args().nth(3).as_deref() == Some("--password-stdin") {
                    let mut s = String::new();
                    std::io::stdin().read_line(&mut s)?;
                    s.trim_end_matches(['\r', '\n']).to_owned()
                } else {
                    rpassword::prompt_password("Hlavní heslo: ")?
                },
            );
            vault::restore(&dir, File::open(path)?, &password)?;
        }
        "serve" => {
            vault::initialized(&dir)?;
            drop(guard);
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()?
                .block_on(api::serve(dir))?;
        }
        _ => {
            return Err(Error::new(
                400,
                "zarovicka [serve|setup-token|backup|restore|healthcheck]",
            ));
        }
    }
    Ok(())
}
