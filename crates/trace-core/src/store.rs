use crate::model::{Recording, Summary};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Recordings live as one JSON file each: `<dir>/<id>.json`.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

/// Ids come from the UI, so they must never be able to escape the folder.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.to_string())
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> io::Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, id: &str) -> io::Result<PathBuf> {
        if !valid_id(id) {
            return Err(bad("invalid recording id"));
        }
        Ok(self.dir.join(format!("{id}.json")))
    }

    /// A fresh id based on the clock, unique within the store.
    pub fn new_id(&self, now_ms: u64) -> String {
        let base = format!("{now_ms:x}");
        let mut id = base.clone();
        let mut n = 1;
        while self.dir.join(format!("{id}.json")).exists() {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }

    pub fn save(&self, rec: &Recording) -> io::Result<()> {
        let path = self.path(&rec.id)?;
        let tmp = path.with_extension("json.tmp");
        let data = serde_json::to_vec(rec).map_err(io::Error::other)?;
        fs::write(&tmp, data)?;
        fs::rename(&tmp, &path)
    }

    pub fn load(&self, id: &str) -> io::Result<Recording> {
        let data = fs::read(self.path(id)?)?;
        serde_json::from_slice(&data).map_err(io::Error::other)
    }

    pub fn delete(&self, id: &str) -> io::Result<()> {
        fs::remove_file(self.path(id)?)
    }

    pub fn rename(&self, id: &str, name: &str) -> io::Result<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 {
            return Err(bad("name must be 1-80 characters"));
        }
        let mut rec = self.load(id)?;
        rec.name = name.to_string();
        self.save(&rec)
    }

    pub fn count(&self) -> usize {
        fs::read_dir(&self.dir)
            .map(|d| {
                d.filter_map(Result::ok)
                    .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                    .count()
            })
            .unwrap_or(0)
    }

    /// Newest first. Unreadable files are skipped rather than failing the whole list.
    pub fn list(&self) -> io::Result<Vec<Summary>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let path = entry?.path();
            if !path.extension().is_some_and(|x| x == "json") {
                continue;
            }
            let Ok(data) = fs::read(&path) else { continue };
            if let Ok(rec) = serde_json::from_slice::<Recording>(&data) {
                out.push(rec.summary());
            }
        }
        out.sort_by_key(|s| std::cmp::Reverse(s.created_ms));
        Ok(out)
    }
}
