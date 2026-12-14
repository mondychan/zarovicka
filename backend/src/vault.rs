//! Callers hold the application's inter-process lock around all database access.
//! The only plaintext on disk is fixed-format cryptographic metadata.
use crate::Error;
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{AeadInPlace, KeyInit},
};
use hkdf::Hkdf;
use rand::{RngCore, rngs::OsRng};
use rusqlite::{Connection, OpenFlags};
use sha2::Sha256;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::TempDir;
use zeroize::Zeroizing;

type Secret = Zeroizing<[u8; 32]>;
const DB: &str = "data.sqlite3";
const MASTER: &str = "master.enc";
const KEYS: &str = "keys";
const MAGIC: &[u8; 8] = b"ZAROV001";
const BACKUP_MAGIC: &[u8; 8] = b"ZBACK001";
// V1: magic, salt, XChaCha20 nonce, encrypted 256-bit key, authentication tag.
const ENVELOPE_SIZE: usize = 8 + 16 + 24 + 32 + 16;
type Envelope = [u8; ENVELOPE_SIZE];

pub struct Unlocked {
    pub db: Connection,
    key: Secret,
}

fn invalid() -> Error {
    Error {
        status: 401,
        message: "Neplatné přihlašovací údaje.".into(),
    }
}

fn damaged() -> Error {
    Error {
        status: 500,
        message: "Úložiště nebo záloha je neúplná či poškozená.".into(),
    }
}

fn random<const N: usize>() -> Result<Zeroizing<[u8; N]>, Error> {
    let mut bytes = Zeroizing::new([0u8; N]);
    OsRng.try_fill_bytes(&mut *bytes).map_err(|_| damaged())?;
    Ok(bytes)
}

enum Credential<'a> {
    Master(&'a str),
    Agent(&'a str, &'a [u8]),
}

impl Credential<'_> {
    fn cipher(&self, salt: &[u8]) -> Result<XChaCha20Poly1305, Error> {
        let mut wrapping_key = Secret::default();
        match self {
            Self::Master(password) => {
                // Format v1 fixes these parameters. Never accept unbounded KDF costs from disk.
                let params = Params::new(65536, 3, 1, Some(32)).map_err(|_| damaged())?;
                let mut memory = vec![argon2::Block::default(); params.block_count()];
                let result = Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
                    .hash_password_into_with_memory(
                        password.as_bytes(),
                        salt,
                        &mut *wrapping_key,
                        &mut memory,
                    );
                for block in &mut memory {
                    use zeroize::Zeroize;
                    block.as_mut().zeroize();
                }
                result.map_err(|_| damaged())?;
            }
            Self::Agent(id, secret) => {
                Hkdf::<Sha256>::new(Some(salt), secret)
                    .expand_multi_info(&[b"zarovicka/api/v1/", id.as_bytes()], &mut *wrapping_key)
                    .map_err(|_| damaged())?;
            }
        }
        Ok(XChaCha20Poly1305::new((&*wrapping_key).into()))
    }

    fn aad(&self) -> &[u8] {
        match self {
            Self::Master(_) => b"zarovicka/master/v1",
            Self::Agent(id, _) => id.as_bytes(),
        }
    }

    fn wrap(&self, key: &Secret) -> Result<Envelope, Error> {
        let mut slot = [0; ENVELOPE_SIZE];
        slot[..8].copy_from_slice(MAGIC);
        slot[8..48].copy_from_slice(&*random::<40>()?);
        let cipher = self.cipher(&slot[8..24])?;
        let mut buf = key.clone();
        let tag = cipher
            .encrypt_in_place_detached(XNonce::from_slice(&slot[24..48]), self.aad(), &mut *buf)
            .map_err(|_| damaged())?;
        slot[48..80].copy_from_slice(&*buf);
        slot[80..].copy_from_slice(&tag);
        Ok(slot)
    }

    fn unwrap(&self, slot: &Envelope) -> Result<Secret, Error> {
        if &slot[..8] != MAGIC {
            return Err(damaged());
        }
        let mut key = Secret::default();
        key.copy_from_slice(&slot[48..80]);
        self.cipher(&slot[8..24])?
            .decrypt_in_place_detached(
                XNonce::from_slice(&slot[24..48]),
                self.aad(),
                &mut *key,
                chacha20poly1305::Tag::from_slice(&slot[80..]),
            )
            .map_err(|_| invalid())?;
        Ok(key)
    }
}

fn read_envelope(path: &Path) -> Result<Envelope, Error> {
    let mut file = File::open(path)?;
    let mut slot = [0; ENVELOPE_SIZE];
    if file.metadata()?.len() != ENVELOPE_SIZE as u64 {
        return Err(damaged());
    }
    file.read_exact(&mut slot)?;
    if &slot[..8] != MAGIC {
        return Err(damaged());
    }
    Ok(slot)
}

fn connect(dir: &Path, key: &Secret, create: bool) -> Result<Connection, Error> {
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let db = Connection::open_with_flags(dir.join(DB), flags)?;
    // Raw SQLCipher key format bypasses redundant per-connection password derivation.
    let mut raw = Zeroizing::new([0_u8; 67]);
    raw[..2].copy_from_slice(b"x'");
    hex::encode_to_slice(&key[..], &mut raw[2..66]).map_err(|_| damaged())?;
    raw[66] = b'\'';
    // SAFETY: the new connection is exclusively owned here. SQLCipher copies
    // the supplied 67 bytes before returning; no SQL string contains the key.
    let status =
        unsafe { rusqlite::ffi::sqlite3_key(db.handle(), raw.as_ptr().cast(), raw.len() as i32) };
    if status != rusqlite::ffi::SQLITE_OK {
        return Err(damaged());
    }
    let _: String = db.query_row("PRAGMA cipher_version", [], |row| row.get(0))?;
    db.execute_batch(
        "PRAGMA cipher_memory_security=ON;
                      PRAGMA temp_store=MEMORY;
                      PRAGMA trusted_schema=OFF;
                      PRAGMA foreign_keys=ON;
                      PRAGMA synchronous=FULL;",
    )?;
    let mode: String = db.query_row("PRAGMA journal_mode=DELETE", [], |row| row.get(0))?;
    if mode != "delete" {
        return Err(damaged());
    }
    db.query_row("SELECT COUNT(*) FROM sqlite_schema", [], |_| Ok(()))?;
    Ok(db)
}

fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

fn write_slot(path: &Path, slot: &Envelope) -> Result<(), Error> {
    let mut file = File::create_new(path)?;
    file.write_all(slot)?;
    file.sync_all()?;
    Ok(())
}

pub fn initialized(root: &Path) -> Result<bool, Error> {
    let dir = root.join("vault");
    match fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Ok(meta) if meta.is_dir() => {}
        _ => return Err(damaged()),
    }
    if !dir.join(KEYS).is_dir() || fs::metadata(dir.join(DB))?.len() < 4096 {
        return Err(damaged());
    }
    read_envelope(&dir.join(MASTER))?;
    Ok(true)
}

fn stage(root: &Path) -> Result<TempDir, Error> {
    if initialized(root)? {
        return Err(Error {
            status: 409,
            message: "Úložiště již existuje.".into(),
        });
    }
    fs::create_dir_all(root)?;
    let staging = tempfile::Builder::new()
        .prefix(".stage-")
        .tempdir_in(root)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(staging.path(), fs::Permissions::from_mode(0o700))?;
    }
    fs::create_dir(staging.path().join(KEYS))?;
    Ok(staging)
}

fn publish(root: &Path, dir: TempDir) -> Result<(), Error> {
    sync_dir(dir.path())?;
    fs::rename(dir.path(), root.join("vault"))?;
    sync_dir(root)?;
    Ok(())
}

pub fn create(
    root: &Path,
    password: &str,
    init: impl FnOnce(&Connection) -> Result<(), Error>,
) -> Result<Unlocked, Error> {
    let dir = stage(root)?;
    let key = random()?;
    let slot = Credential::Master(password).wrap(&key)?;
    write_slot(&dir.path().join(MASTER), &slot)?;
    {
        let db = connect(dir.path(), &key, true)?;
        init(&db)?;
        if !db.is_autocommit()
            || db.path().is_none()
            || fs::metadata(dir.path().join(DB))?.len() < 4096
        {
            return Err(damaged());
        }
    }
    publish(root, dir)?;
    let db = connect(&root.join("vault"), &key, false)?;
    Ok(Unlocked { db, key })
}

pub fn unlock(root: &Path, password: &str) -> Result<Unlocked, Error> {
    if !initialized(root)? {
        return Err(invalid());
    }
    let dir = root.join("vault");
    let key = Credential::Master(password).unwrap(&read_envelope(&dir.join(MASTER))?)?;
    let db = connect(&dir, &key, false)?;
    Ok(Unlocked { db, key })
}

fn token_path(root: &Path, id: &str) -> Result<PathBuf, Error> {
    if id.len() != 32
        || !id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(invalid());
    }
    Ok(root.join("vault").join(KEYS).join(format!("{id}.enc")))
}

pub fn issue(root: &Path, v: &Unlocked) -> Result<(String, String), Error> {
    let id = hex::encode(*random::<16>()?);
    let secret = random::<32>()?;
    let slot = Credential::Agent(&id, &*secret).wrap(&v.key)?;
    write_slot(&token_path(root, &id)?, &slot)?;
    sync_dir(&root.join("vault").join(KEYS))?;
    let mut token = format!("zar1.{id}.");
    token.push_str(&Zeroizing::new(hex::encode(&secret[..])));
    Ok((id, token))
}

pub fn by_token(root: &Path, token: &str) -> Result<(Unlocked, String), Error> {
    let (id, encoded) = token
        .strip_prefix("zar1.")
        .and_then(|s| s.split_once('.'))
        .ok_or_else(invalid)?;
    let path = token_path(root, id)?;
    let mut secret = Secret::default();
    if encoded.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(invalid());
    }
    hex::decode_to_slice(encoded, &mut *secret).map_err(|_| invalid())?;
    let slot = read_envelope(&path).map_err(|_| invalid())?;
    let key = Credential::Agent(id, &*secret).unwrap(&slot)?;
    let db = connect(&root.join("vault"), &key, false)?;
    Ok((Unlocked { db, key }, id.to_owned()))
}

pub fn revoke(root: &Path, id: &str) -> Result<(), Error> {
    let path = token_path(root, id)?;
    match fs::remove_file(path) {
        Ok(()) => sync_dir(&root.join("vault").join(KEYS))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

/// Stream a snapshot while the parent holds the database lock. Access-key
/// slots are deliberately excluded. A hot rollback journal needs recovery first.
pub fn backup(root: &Path, mut output: impl Write) -> Result<(), Error> {
    let dir = root.join("vault");
    if !initialized(root)?
        || dir.join("data.sqlite3-journal").try_exists()?
        || dir.join("data.sqlite3-wal").try_exists()?
    {
        return Err(damaged());
    }
    let slot = read_envelope(&dir.join(MASTER))?;
    let mut db = File::open(dir.join(DB))?;
    let len = db.metadata()?.len();
    output.write_all(BACKUP_MAGIC)?;
    output.write_all(&slot)?;
    output.write_all(&len.to_le_bytes())?;
    if io::copy(&mut db, &mut output)? != len {
        return Err(damaged());
    }
    output.flush()?;
    Ok(())
}

/// Authenticate the master envelope, all SQLCipher pages and SQLite structure
/// before publishing. Restoration never replaces an existing vault.
pub fn restore(root: &Path, mut input: impl Read, password: &str) -> Result<(), Error> {
    let dir = stage(root)?;
    let mut magic = [0; 8];
    input.read_exact(&mut magic)?;
    if &magic != BACKUP_MAGIC {
        return Err(damaged());
    }
    let mut slot = [0; ENVELOPE_SIZE];
    input.read_exact(&mut slot)?;
    let key = Credential::Master(password).unwrap(&slot)?;
    write_slot(&dir.path().join(MASTER), &slot)?;
    let mut size = [0; 8];
    input.read_exact(&mut size)?;
    let len = u64::from_le_bytes(size);
    {
        let mut file = File::create_new(dir.path().join(DB))?;
        if len < 4096
            || !len.is_multiple_of(4096)
            || io::copy(&mut input.by_ref().take(len), &mut file)? != len
            || input.read(&mut [0])? != 0
        {
            return Err(damaged());
        }
        file.sync_all()?;
    }
    {
        let db = connect(dir.path(), &key, false)?;
        let page_count: u64 = db.query_row("PRAGMA page_count", [], |row| row.get(0))?;
        if page_count != len / 4096 {
            return Err(damaged());
        }
        if db
            .prepare("PRAGMA cipher_integrity_check")?
            .query([])?
            .next()?
            .is_some()
        {
            return Err(damaged());
        }
        let integrity: String = db.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        if integrity != "ok" {
            return Err(damaged());
        }
        db.execute("DELETE FROM api_keys", [])?;
    }
    publish(root, dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(db: &Connection) -> Result<(), Error> {
        db.execute_batch(
            "CREATE TABLE api_keys(id TEXT PRIMARY KEY);
                          CREATE TABLE jobs(note TEXT);
                          INSERT INTO jobs VALUES ('syntetická položka');",
        )?;
        Ok(())
    }

    fn note(v: &Unlocked) -> String {
        v.db.query_row("SELECT note FROM jobs", [], |row| row.get(0))
            .unwrap()
    }

    fn check_ciphertext(data: &[u8], needles: &[&str]) {
        for needle in needles {
            assert!(!data.windows(needle.len()).any(|s| s == needle.as_bytes()));
        }
    }

    #[test]
    fn agent_slot_is_bound_to_its_id() -> Result<(), Error> {
        let key = random()?;
        let secret = random::<32>()?;
        let first = Credential::Agent("first", &*secret);
        let second = Credential::Agent("second", &*secret);
        let mut wrapped = first.wrap(&key)?;
        assert!(second.unwrap(&wrapped).is_err());
        wrapped[48] ^= 1;
        assert!(first.unwrap(&wrapped).is_err());
        Ok(())
    }

    #[test]
    fn restart_backup_restore_and_revoke() -> Result<(), Error> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let password = hex::encode(*random::<24>()?);
        let vault = create(root, &password, setup)?;
        assert!(initialized(root)?);
        assert!(create(root, &password, setup).is_err());
        let (id, token) = issue(root, &vault)?;
        vault.db.execute("INSERT INTO api_keys VALUES (?)", [&id])?;
        let (other, second) = issue(root, &vault)?;
        let note_text = note(&vault);
        let mut snapshot = vec![];
        backup(root, &mut snapshot)?;
        let forbidden = [
            "SQLite format 3",
            &note_text,
            &password,
            &token,
            &token[38..],
            &id,
        ];
        check_ciphertext(&snapshot, &forbidden);
        for path in [
            root.join("vault").join(MASTER),
            root.join("vault").join(DB),
            token_path(root, &id)?,
        ] {
            check_ciphertext(&fs::read(path)?, &forbidden);
        }
        drop(vault);
        assert!(unlock(root, "invalid").is_err());
        let (api, api_id) = by_token(root, &token)?;
        assert_eq!(api_id, id);
        assert_eq!(note(&api), note_text);
        assert!(by_token(root, &token.replace(&id, &other)).is_err());
        drop(api);
        revoke(root, &id)?;
        assert!(by_token(root, &token).is_err());
        assert_eq!(note(&by_token(root, &second)?.0), note_text);
        assert_eq!(note(&unlock(root, &password)?), note_text);

        let restored = tempfile::tempdir()?;
        let destination = restored.path();
        assert!(restore(destination, &snapshot[..], "invalid").is_err());
        assert!(!initialized(destination)?);
        let mut broken = snapshot.clone();
        let last = broken.last_mut().unwrap();
        *last ^= 1;
        assert!(restore(destination, &broken[..], &password).is_err());
        assert!(!initialized(destination)?);
        restore(destination, &snapshot[..], &password)?;
        assert!(restore(destination, &snapshot[..], &password).is_err());
        assert!(by_token(destination, &second).is_err());
        let recovered = unlock(destination, &password)?;
        assert_eq!(note(&recovered), note_text);
        let count: u32 = recovered
            .db
            .query_row("SELECT count(*) FROM api_keys", [], |row| row.get(0))?;
        assert_eq!(count, 0);
        Ok(())
    }

    #[test]
    fn damaged_storage_and_failed_setup_do_not_publish() -> Result<(), Error> {
        let dir = tempfile::tempdir()?;
        let password = hex::encode(*random::<24>()?);
        assert!(
            create(dir.path(), &password, |db| {
                setup(db)?;
                Err(damaged())
            })
            .is_err()
        );
        assert!(!initialized(dir.path())?);
        fs::create_dir(dir.path().join("vault"))?;
        assert!(initialized(dir.path()).is_err());
        assert!(create(dir.path(), &password, setup).is_err());
        Ok(())
    }
}
