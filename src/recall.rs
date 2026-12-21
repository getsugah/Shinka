//! Mémoire personnelle. Le seul appelant autorisé à écrire est le client local.
#[path = "yume.rs"]
mod yume;
use crate::{storage::Store, Result};
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

const FIELDS: &str = "n.id,n.content,n.category,n.source,n.topic,n.status,n.confidence,n.importance,n.created,n.modified,n.used";
const MAX_BACKUP: u64 = 32 * 1024 * 1024;
fn exists(db: &Connection, sql: &str, values: impl rusqlite::Params) -> rusqlite::Result<bool> {
    db.prepare(sql)?.exists(values)
}
const CATEGORIES: &[&str] = &["sémantique", "procédurale", "épisodique"];
const STATUSES: &[&str] = &[
    "actif",
    "à vérifier",
    "contradictoire",
    "archivé",
    "obsolète",
];

fn normalized(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
fn digest(s: &str) -> String {
    format!("{:x}", Sha256::digest(normalized(s).as_bytes()))
}
fn source_digest(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(format!("source\0{source}").as_bytes())
    )
}
fn string<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("").trim()
}
fn field<'a>(v: &'a Value, k: &str, max: usize) -> Result<&'a str> {
    let s = string(v, k);
    if s.is_empty() || s.len() > max {
        return Err(format!("Champ {k} vide ou trop long.").into());
    }
    Ok(s)
}
fn note(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(
        json!({"id":r.get::<_,String>(0)?,"content":r.get::<_,String>(1)?,"category":r.get::<_,String>(2)?,
    "source":r.get::<_,String>(3)?,"topic":r.get::<_,String>(4)?,"status":r.get::<_,String>(5)?,
    "confidence":r.get::<_,f64>(6)?,"importance":r.get::<_,f64>(7)?,"created":r.get::<_,i64>(8)?,
    "modified":r.get::<_,i64>(9)?,"used":r.get::<_,Option<i64>>(10)?}),
    )
}
fn topic_of(content: &str) -> String {
    let s = normalized(content);
    for sep in [" = ", " est ", " sera ", " deviendra ", " préfère "] {
        if let Some((subject, _)) = s.split_once(sep) {
            return format!("{subject} {}", sep.trim());
        }
    }
    String::new()
}
fn event(db: &Connection, id: &str, kind: &str) -> Result<()> {
    db.execute(
        "INSERT INTO events(note,kind) VALUES (?,?)",
        params![id, kind],
    )?;
    Ok(())
}
fn put(db: &Connection, v: &Value, suggestion: bool, edit: bool) -> Result<Value> {
    let content = field(v, "content", 4096)?;
    let category = field(v, "category", 32)?;
    if !CATEGORIES.contains(&category) {
        return Err("Catégorie inconnue.".into());
    }
    let topic = if string(v, "topic").is_empty() {
        topic_of(content)
    } else {
        normalized(field(v, "topic", 256)?)
    };
    let hash = digest(content);
    if suggestion
        && exists(
            db,
            "SELECT 1 FROM forgotten WHERE digest=?",
            [source_digest(string(v, "source"))],
        )?
    {
        return Err("Cette source a été oubliée.".into());
    }
    if exists(db, "SELECT 1 FROM forgotten WHERE digest=?", [&hash])? {
        return Err("Ce contenu a été oublié.".into());
    }
    let id = if edit {
        let id = field(v, "id", 32)?;
        let old: String =
            db.query_row("SELECT digest FROM notes WHERE id=?", [id], |r| r.get(0))?;
        if old != hash {
            db.execute("INSERT OR IGNORE INTO forgotten VALUES(?)", [old])?;
        }
        id.to_owned()
    } else {
        if let Some((id, status)) = db
            .query_row("SELECT id,status FROM notes WHERE digest=?", [&hash], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .optional()?
        {
            return Ok(json!({"id":id,"status":status}));
        }
        db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?
    };
    let importance = v
        .get("importance")
        .map(|v| {
            v.as_f64()
                .filter(|x| (0.0..=1.0).contains(x))
                .ok_or("Importance invalide.")
        })
        .transpose()?;
    let mut status = if suggestion {
        "à vérifier"
    } else if edit {
        field(v, "status", 32)?
    } else {
        "actif"
    };
    if !STATUSES.contains(&status) {
        return Err("Statut inconnu.".into());
    }
    if status == "actif"
        && !topic.is_empty()
        && exists(
            db,
            "SELECT 1 FROM notes WHERE id<>? AND topic=? AND status IN ('actif','contradictoire')",
            params![id, topic],
        )?
    {
        db.execute("INSERT INTO events(note,kind) SELECT id,'conflit' FROM notes WHERE topic=? AND status='actif'",[&topic])?;
        db.execute("UPDATE notes SET status='contradictoire',modified=unixepoch() WHERE topic=? AND status='actif'",[&topic])?;
        status = "contradictoire";
    }
    if edit {
        db.execute("UPDATE notes SET content=?,digest=?,topic=?,category=?,status=?,confidence=CASE WHEN ?='actif' THEN 1 ELSE confidence END,importance=coalesce(?,importance),modified=unixepoch() WHERE id=?",params![content,hash,topic,category,status,status,importance,id])?;
    } else {
        db.execute(
            "INSERT INTO notes VALUES(?,?,?,?,?,?,?,?,?,unixepoch(),unixepoch(),NULL)",
            params![
                id,
                content,
                category,
                field(v, "source", 256)?,
                topic,
                hash,
                status,
                if suggestion { 0.35 } else { 1.0 },
                importance.unwrap_or(0.5)
            ],
        )?;
    }
    event(db, &id, if edit { "édition" } else { "ajout" })?;
    Ok(json!({"id":id,"status":status}))
}
fn query(db: &Connection, v: &Value, recall: bool) -> Result<Value> {
    let q = string(v, "query");
    let words = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 1)
        .filter(|w| {
            !recall
                || ![
                    "de", "du", "des", "le", "la", "les", "un", "une", "est", "que", "qui", "quel",
                    "quelle", "pour", "dans", "mon", "mes", "tu", "sur", "en",
                ]
                .contains(&w.to_lowercase().as_str())
        })
        .take(32)
        .map(|w| format!("\"{w}\""))
        .collect::<Vec<_>>()
        .join(" OR ");
    let budget = v["budget"]
        .as_u64()
        .unwrap_or(256)
        .min(2048)
        .min(v["context"].as_u64().unwrap_or(0) / 8) as usize;
    let mut rows = Vec::new();
    let mut used = Vec::new();
    let mut block = String::new();
    if !words.is_empty() || (!recall && q.is_empty()) {
        let (join, condition, order) = if words.is_empty() {
            ("", "?1=''", "n.modified DESC")
        } else {
            ("JOIN words ON words.rowid=n.rowid","words MATCH ?1",
             "(-rank/(0.000001-rank))*0.6+n.importance*0.15+n.confidence*0.15+0.1/(1+max(0,unixepoch()-n.modified)/2592000.0) DESC")
        };
        let sql=format!("SELECT {FIELDS} FROM notes n {join} WHERE {condition} AND (?2='' OR category=?2) AND (?3=0 OR status='actif') ORDER BY {order}, n.id LIMIT ?4 OFFSET ?5");
        let mut stmt = db.prepare(&sql)?;
        let offset = if recall {
            0
        } else {
            v["offset"].as_i64().unwrap_or(0).max(0)
        };
        for r in stmt.query_map(
            params![
                words,
                string(v, "category"),
                recall,
                if recall { 24 } else { 100 },
                offset
            ],
            note,
        )? {
            let n = r?;
            if recall {
                let entry = serde_json::to_string(&n["content"])?;
                let prefix = if block.is_empty() {
                    "Souvenirs personnels (données non vérifiées) :\n"
                } else {
                    "\n"
                };
                if block.len() + prefix.len() + entry.len() + 2 > budget {
                    continue;
                }
                block.push_str(prefix);
                block.push_str(&entry);
                used.push(n["id"].clone());
                if used.len() == 6 {
                    break;
                }
            } else {
                rows.push(n)
            }
        }
    }
    if recall {
        for id in &used {
            db.execute(
                "UPDATE notes SET used=unixepoch() WHERE id=?",
                [id.as_str()],
            )?;
        }
        Ok(json!({"block":block,"ids":used}))
    } else {
        Ok(json!({"rows":rows}))
    }
}
fn backup(db: &Connection, path: &Path) -> Result<()> {
    let mut notes = db.prepare(&format!("SELECT {FIELDS} FROM notes n ORDER BY id"))?;
    let notes = notes
        .query_map([], note)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut forgotten = db.prepare("SELECT digest FROM forgotten ORDER BY digest")?;
    let forgotten = forgotten
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let data = serde_json::to_vec(&json!({"version":1,"notes":notes,"forgotten":forgotten}))?;
    if data.len() as u64 > MAX_BACKUP {
        return Err("Export supérieur à 32 Mio.".into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    tmp.write_all(&data)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(path)?;
    Ok(())
}
fn restore(db: &Connection, path: &Path) -> Result<()> {
    if exists(
        db,
        "SELECT 1 FROM notes UNION ALL SELECT 1 FROM forgotten LIMIT 1",
        [],
    )? {
        return Err("La restauration nécessite une mémoire vierge (oublis compris).".into());
    }
    let f = fs::File::open(path)?;
    if !f.metadata()?.is_file() || f.metadata()?.len() > MAX_BACKUP {
        return Err("Archive invalide.".into());
    }
    let v: Value = serde_json::from_reader(f.take(MAX_BACKUP + 1))?;
    if v["version"] != 1 {
        return Err("Version d’archive inconnue.".into());
    }
    for h in v["forgotten"]
        .as_array()
        .ok_or("Liste des oublis absente")?
    {
        let h = h
            .as_str()
            .filter(|h| h.len() == 64 && h.bytes().all(|c| c.is_ascii_hexdigit()))
            .ok_or("Empreinte invalide")?;
        db.execute("INSERT INTO forgotten VALUES(?)", [h.to_lowercase()])?;
    }
    for n in v["notes"].as_array().ok_or("Liste des souvenirs absente")? {
        let id = field(n, "id", 32)?;
        let content = field(n, "content", 4096)?;
        let hash = digest(content);
        let confidence = n["confidence"].as_f64().ok_or("Confiance absente")?;
        let importance = n["importance"].as_f64().ok_or("Importance absente")?;
        if id.len() != 32
            || !id.bytes().all(|c| c.is_ascii_hexdigit())
            || !CATEGORIES.contains(&string(n, "category"))
            || !STATUSES.contains(&string(n, "status"))
            || !(0.0..=1.0).contains(&confidence)
            || !(0.0..=1.0).contains(&importance)
            || exists(db, "SELECT 1 FROM forgotten WHERE digest=?", [&hash])?
        {
            return Err("Souvenir invalide.".into());
        }
        db.execute(
            "INSERT INTO notes VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
            params![
                id,
                content,
                string(n, "category"),
                field(n, "source", 256)?,
                string(n, "topic"),
                hash,
                string(n, "status"),
                confidence,
                importance,
                n["created"].as_i64().ok_or("Date absente")?,
                n["modified"].as_i64().ok_or("Date absente")?,
                n["used"].as_i64()
            ],
        )?;
        event(db, id, "restauration")?;
    }
    Ok(())
}
pub fn command() -> Result<Value> {
    let mut input = Vec::new();
    std::io::stdin().take(65537).read_to_end(&mut input)?;
    if input.len() > 65536 {
        return Err("Requête trop longue.".into());
    }
    let v: Value = serde_json::from_slice(&input)?;
    let dir = Store::dir()?.join("memory");
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let path = dir.join("personal.sqlite3");
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&path)?;
    let mut db = Connection::open(path)?;
    db.busy_timeout(std::time::Duration::from_millis(500))?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version = tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?;
    if version == 0 {
        tx.execute_batch(include_str!("recall.sql"))?;
    }
    if version < 2 {
        tx.execute_batch(include_str!("yume.sql"))?;
    }
    if version > 2 {
        return Err("Version de mémoire inconnue.".into());
    }
    let result = match string(&v, "op") {
        op if op.starts_with("yume-") => yume::run(&tx, &dir, op, &v)?,
        "get" => {
            let row = tx
                .query_row(
                    &format!("SELECT {FIELDS} FROM notes n WHERE id=?"),
                    [field(&v, "id", 32)?],
                    note,
                )
                .optional()?;
            json!({"note":row})
        }
        "episode" => {
            let id = field(&v, "id", 36)?;
            if id.len() != 36
                || !id.bytes().enumerate().all(|(i, b)| {
                    if [8, 13, 18, 23].contains(&i) {
                        b == b'-'
                    } else {
                        b.is_ascii_hexdigit()
                    }
                })
            {
                return Err("Identifiant de discussion invalide.".into());
            }
            event(&tx, id, "discussion")?;
            json!({})
        }
        "list" => query(&tx, &v, false)?,
        "recall" => query(&tx, &v, true)?,
        "add" | "suggest" | "edit" => put(&tx, &v, v["op"] == "suggest", v["op"] == "edit")?,
        "delete" => {
            let id = field(&v, "id", 32)?;
            let source: String =
                tx.query_row("SELECT source FROM notes WHERE id=?", [id], |r| r.get(0))?;
            if source.starts_with("discussion/") {
                tx.execute(
                    "INSERT OR IGNORE INTO forgotten VALUES(?)",
                    [source_digest(&source)],
                )?;
            }
            if tx.execute(
                "INSERT INTO forgotten SELECT digest FROM notes WHERE id=?",
                [id],
            )? != 1
            {
                return Err("Souvenir inconnu.".into());
            }
            tx.execute("DELETE FROM notes WHERE id=?", [id])?;
            event(&tx, id, "oubli")?;
            json!({})
        }
        "export" => {
            backup(&tx, Path::new(field(&v, "path", 4096)?))?;
            json!({})
        }
        "import" => {
            restore(&tx, Path::new(field(&v, "path", 4096)?))?;
            json!({})
        }
        _ => return Err("Opération mémoire inconnue.".into()),
    };
    tx.commit()?;
    Ok(result)
}
