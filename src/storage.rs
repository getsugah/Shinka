use crate::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{env, fs::DirBuilder, os::unix::fs::DirBuilderExt, path::PathBuf};

pub struct Store(Connection);
impl Store {
    pub fn dir() -> Result<PathBuf> {
        let base = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
            .ok_or("HOME absent")?;
        Ok(base.join("shinka"))
    }
    pub fn open() -> Result<Self> {
        let dir = Self::dir()?;
        DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
        let db = Connection::open(dir.join("benchmarks.sqlite3"))?;
        db.execute_batch("PRAGMA foreign_keys=ON;
CREATE TABLE IF NOT EXISTS runs(id INTEGER PRIMARY KEY, created TEXT DEFAULT CURRENT_TIMESTAMP,
config TEXT NOT NULL, state TEXT NOT NULL DEFAULT 'running', result TEXT);
CREATE TABLE IF NOT EXISTS selected(slot INTEGER PRIMARY KEY CHECK(slot=1),run INTEGER REFERENCES runs(id));
CREATE TABLE IF NOT EXISTS models(id INTEGER PRIMARY KEY,path TEXT UNIQUE NOT NULL,info TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS trials(run INTEGER REFERENCES runs(id), ordinal INTEGER, data TEXT NOT NULL, PRIMARY KEY(run,ordinal));")?;
        Ok(Self(db))
    }
    pub fn lock_benchmark(&self) -> Result<std::fs::File> {
        let path =
            PathBuf::from(self.0.path().ok_or("base SQLite sans chemin")?).with_extension("lock");
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        file.try_lock()
            .map_err(|e| format!("verrou de benchmark indisponible : {e}"))?;
        Ok(file)
    }
    pub fn start(&mut self, config: Value, resume: Option<i64>) -> Result<(i64, Vec<[f64; 2]>)> {
        let tx = self.0.transaction()?;
        tx.execute("INSERT INTO runs(config) VALUES (?)", [config.to_string()])?;
        let id = tx.last_insert_rowid();
        let mut rates = Vec::new();
        if let Some(old) = resume {
            if old >= id || old <= 0 {
                return Err("session inconnue".into());
            }
            let (state, raw): (String, String) =
                tx.query_row("SELECT state,config FROM runs WHERE id=?", [old], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?;
            if !matches!(state.as_str(), "cancelled" | "running") {
                return Err("seule une session interrompue peut être reprise".into());
            }
            let previous: Value = serde_json::from_str(&raw)?;
            if previous["identity"].is_null() || previous["identity"] != config["identity"] {
                return Err("modèle, paramètres, moteur ou matériel différents".into());
            }
            let mut query = tx.prepare(
                "SELECT ordinal,data FROM trials WHERE run=? AND ordinal>0 ORDER BY ordinal",
            )?;
            let mut rows = query.query([old])?;
            while let Some(row) = rows.next()? {
                let ordinal: u32 = row.get(0)?;
                let raw: String = row.get(1)?;
                let trial: Value = serde_json::from_str(&raw)?;
                if trial.get("error").is_some() {
                    break;
                }
                if ordinal as usize != rates.len() + 1 || trial["warmup"] != false {
                    return Err("historique incohérent".into());
                }
                let rate = |key: &str| {
                    trial[key]
                        .as_f64()
                        .filter(|v| v.is_finite() && *v > 0.)
                        .ok_or("mesure invalide")
                };
                rates.push([rate("prompt_tps")?, rate("decode_tps")?]);
                tx.execute(
                    "INSERT INTO trials VALUES (?,?,?)",
                    params![id, ordinal, raw],
                )?;
            }
            tx.execute(
                "UPDATE runs SET state='interrupted' WHERE id=? AND state='running'",
                [old],
            )?;
        }
        tx.commit()?;
        Ok((id, rates))
    }
    pub fn record(&self, id: i64, n: u32, data: Value) -> Result<()> {
        self.0.execute(
            "INSERT INTO trials VALUES (?,?,?)",
            params![id, n, data.to_string()],
        )?;
        Ok(())
    }
    pub fn finish(&self, id: i64, state: &str, result: &Value) -> Result<()> {
        self.0.execute(
            "UPDATE runs SET state=?,result=? WHERE id=?",
            params![state, result.to_string(), id],
        )?;
        Ok(())
    }
    pub fn active(&self) -> Result<Option<i64>> {
        Ok(self
            .0
            .query_row("SELECT run FROM selected WHERE slot=1", [], |row| {
                row.get(0)
            })
            .optional()?)
    }
    pub fn activate(&self, id: i64) -> Result<()> {
        self.0.execute(
            "INSERT INTO selected VALUES(1,?) ON CONFLICT(slot) DO UPDATE SET run=excluded.run",
            [id],
        )?;
        Ok(())
    }
    pub fn register(&self, info: &Value) -> Result<Value> {
        let path = info["path"].as_str().ok_or("chemin manquant")?;
        let id:i64=self.0.query_row("INSERT INTO models(path,info) VALUES(?,?) ON CONFLICT(path) DO UPDATE SET info=excluded.info RETURNING id",params![path,info.to_string()],|r|r.get(0))?;
        Ok(json!({"id":id,"path":path,"sha256":info["sha256"]}))
    }
    pub fn models(&self) -> Result<Value> {
        let mut stmt=self.0.prepare("SELECT id,path,json_extract(info,'$.metadata.\"general.name\"'),json_extract(info,'$.sha256'),json_extract(info,'$.bytes'),(SELECT max(value) FROM json_each(info,'$.metadata') WHERE key LIKE '%.context_length') FROM models ORDER BY id DESC")?;
        let rows=stmt.query_map([],|r| Ok(json!({"id":r.get::<_,i64>(0)?,"path":r.get::<_,String>(1)?,"name":r.get::<_,Option<String>>(2)?,"sha256":r.get::<_,String>(3)?,"bytes":r.get::<_,Option<i64>>(4)?,"context_length":r.get::<_,Option<i64>>(5)?})))?;
        Ok(Value::Array(rows.collect::<rusqlite::Result<_>>()?))
    }
    pub fn model_path(&self, id: i64) -> Result<String> {
        self.0
            .query_row("SELECT path FROM models WHERE id=?", [id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| "modèle introuvable".into())
    }
    pub fn unregister(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM models WHERE id=?", [id])?;
        Ok(())
    }
    pub fn profiles(&self, id: Option<i64>) -> Result<Value> {
        let mut q=self.0.prepare("SELECT id,created,config,result FROM runs WHERE state='completed' AND json_extract(config,'$.kind')='optimization' AND (?1 IS NULL OR id=?1) ORDER BY id DESC")?;
        let mut rows = q.query([id])?;
        let mut profiles = vec![];
        while let Some(row) = rows.next()? {
            let config: Value = serde_json::from_str(row.get_ref(2)?.as_str()?)?;
            let report: Value = serde_json::from_str(row.get_ref(3)?.as_str()?)?;
            if id.is_some() {
                return Ok(json!({"config":config,"report":report}));
            }
            profiles.push(json!({"id":row.get::<_,i64>(0)?,"utc":row.get::<_,String>(1)?,"model":config["model"]["path"],"context":config["context"],"winner":report["winner"],"split":crate::placement::split(&config["model"],&report["winner"]["parameters"])}));
        }
        if id.is_some() {
            return Err("profil introuvable".into());
        }
        Ok(json!(profiles))
    }
    pub fn history(&self, id: Option<i64>) -> Result<Value> {
        let mut stmt=self.0.prepare("SELECT id,created,state,config,result FROM runs WHERE ?1 IS NULL OR id=?1 ORDER BY id DESC LIMIT 20")?;
        let mut rows = stmt.query([id])?;
        let mut runs = vec![];
        while let Some(row) = rows.next()? {
            let config: Value = serde_json::from_str(row.get_ref(3)?.as_str()?)?;
            let result: Option<String> = row.get(4)?;
            let mut run = json!({"id":row.get::<_,i64>(0)?,"utc":row.get::<_,String>(1)?,"state":row.get::<_,String>(2)?,"device":config["device"],"model":config["model"]["path"],"result":serde_json::from_str::<Value>(result.as_deref().unwrap_or("null"))?});
            if let Some(key) = id {
                run["config"] = config;
                let mut trials = self
                    .0
                    .prepare("SELECT data FROM trials WHERE run=? ORDER BY ordinal")?;
                let mut data = vec![];
                for item in trials.query_map([key], |r| r.get::<_, String>(0))? {
                    data.push(serde_json::from_str::<Value>(&item?)?)
                }
                run["trials"] = json!(data);
            }
            runs.push(run);
        }
        Ok(json!(runs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resume_preserves_source_and_skips_failed_trials() {
        let mut store = Store(Connection::open_in_memory().unwrap());
        store.0.execute_batch("CREATE TABLE runs(id INTEGER PRIMARY KEY,config TEXT,state TEXT DEFAULT 'running',result TEXT);
CREATE TABLE trials(run INTEGER,ordinal INTEGER,data TEXT);").unwrap();
        let config = json!({"identity":{"sha256":"abc","context":512}});
        let (id, _) = store.start(config.clone(), None).unwrap();
        store.record(id, 0, json!({"warmup":true})).unwrap();
        store
            .record(
                id,
                1,
                json!({"warmup":false,"prompt_tps":10,"decode_tps":3}),
            )
            .unwrap();
        store.record(id, 2, json!({"error":"annulation"})).unwrap();
        assert!(store
            .start(json!({"identity":{"sha256":"xyz"}}), Some(id))
            .is_err());
        let (new, rates) = store.start(config.clone(), Some(id)).unwrap();
        assert_eq!(rates, vec![[10., 3.]]);
        assert_eq!(new, id + 1);
        let count = |key: i64| {
            store
                .0
                .query_row("SELECT count(*) FROM trials WHERE run=?", [key], |r| {
                    r.get::<_, i64>(0)
                })
                .unwrap()
        };
        assert_eq!(count(id), 3);
        assert_eq!(count(new), 1);
        store.finish(new, "completed", &json!({})).unwrap();
        assert!(store.start(config, Some(new)).is_err());
    }
}
