//! Folders of named TOML files: presets and contours (DESIGN.md, Presets, Storage; Contours,
//! Storage). Items are identified by their file stem, the slug of their name.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A kind of item kept in a [`Store`].
pub trait Stored: Sized {
    /// What the item is called in messages ("preset").
    const KIND: &'static str;
    fn parse(text: &str) -> Result<Self, StoreError>;
    fn to_toml(&self) -> String;
    fn name(&self) -> &str;
    fn set_name(&mut self, name: String);

    fn read(path: &Path) -> Result<Self, StoreError> {
        Self::parse(&fs::read_to_string(path)?)
    }

    fn write(&self, path: &Path) -> Result<(), StoreError> {
        write_atomic(path, self.to_toml().as_bytes())?;
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("not a valid TinCan {kind}: {message}")]
    Invalid { kind: &'static str, message: String },
    #[error("this {kind} was made by a newer version of TinCan (format {found}, this version reads up to {supported})")]
    NewerFormat { kind: &'static str, found: u32, supported: u32 },
    #[error("a {kind} named \"{name}\" already exists")]
    NameTaken { kind: &'static str, name: String },
    #[error("a {kind} name can't be empty")]
    EmptyName { kind: &'static str },
}

impl StoreError {
    pub fn invalid(kind: &'static str, message: impl ToString) -> StoreError {
        StoreError::Invalid { kind, message: message.to_string() }
    }
}

/// Check a file's `format` before parsing the rest, so a newer file is reported as such
/// rather than as invalid.
pub fn check_format(kind: &'static str, text: &str, supported: u32) -> Result<(), StoreError> {
    #[derive(serde::Deserialize)]
    struct Version {
        format: u32,
    }
    let version: Version = toml::from_str(text).map_err(|e| StoreError::invalid(kind, e))?;
    if version.format > supported {
        return Err(StoreError::NewerFormat { kind, found: version.format, supported });
    }
    Ok(())
}

/// Write via a temporary file and rename, so a crash never leaves a half-written file.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, contents)?;
    fs::rename(&tmp, path)
}

/// File stem for a name. Two names with the same slug count as the same name. (Flatiron
/// copies this rule; keep them in step.)
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() && !name.trim().is_empty() { "preset".to_string() } else { out }
}

/// When a file was last changed, as far as can be seen without reading it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
    inode: u64,
}

/// A folder of items of one kind, one file each.
pub struct Store<T> {
    dir: PathBuf,
    kind: PhantomData<fn() -> T>,
}

impl<T> Clone for Store<T> {
    fn clone(&self) -> Self {
        Store { dir: self.dir.clone(), kind: PhantomData }
    }
}

impl<T> std::fmt::Debug for Store<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store").field("dir", &self.dir).finish()
    }
}

impl<T: Stored> Store<T> {
    pub fn new(dir: PathBuf) -> Store<T> {
        Store { dir, kind: PhantomData }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.toml"))
    }

    pub fn exists(&self, id: &str) -> bool {
        self.path(id).exists()
    }

    /// The `.toml` files in the folder, by id.
    fn files(&self) -> Vec<(String, PathBuf)> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .filter_map(|p| Some((p.file_stem()?.to_str()?.to_string(), p)))
            .collect()
    }

    /// All readable items as (id, item), sorted by name. Unreadable files are reported
    /// separately.
    #[allow(clippy::type_complexity)]
    pub fn list(&self) -> (Vec<(String, T)>, Vec<(PathBuf, StoreError)>) {
        let mut items = Vec::new();
        let mut errors = Vec::new();
        for (id, path) in self.files() {
            match T::read(&path) {
                Ok(p) => items.push((id, p)),
                Err(e) => errors.push((path, e)),
            }
        }
        items.sort_by_key(|(_, p)| p.name().to_lowercase());
        (items, errors)
    }

    /// A stamp for every file, by id, to detect changes made by other programs.
    pub fn stamps(&self) -> HashMap<String, FileStamp> {
        use std::os::unix::fs::MetadataExt;
        self.files()
            .into_iter()
            .filter_map(|(id, path)| {
                let meta = fs::metadata(&path).ok()?;
                Some((id, FileStamp { modified: meta.modified().ok(), len: meta.len(), inode: meta.ino() }))
            })
            .collect()
    }

    pub fn load(&self, id: &str) -> Result<T, StoreError> {
        T::read(&self.path(id))
    }

    /// Overwrite the item stored as `id`.
    pub fn save(&self, id: &str, item: &T) -> Result<(), StoreError> {
        item.write(&self.path(id))
    }

    /// The id a new item named `name` would get, if the name is free.
    pub fn check_new_name(&self, name: &str) -> Result<String, StoreError> {
        let id = slug(name);
        if id.is_empty() {
            return Err(StoreError::EmptyName { kind: T::KIND });
        }
        if self.exists(&id) {
            return Err(StoreError::NameTaken { kind: T::KIND, name: name.trim().to_string() });
        }
        Ok(id)
    }

    /// Store an item under a new name. Returns its id.
    pub fn create(&self, item: &T) -> Result<String, StoreError> {
        let id = self.check_new_name(item.name())?;
        self.save(&id, item)?;
        Ok(id)
    }

    /// A name based on `base` that no stored item uses.
    pub fn unused_name(&self, base: &str) -> String {
        if self.check_new_name(base).is_ok() {
            return base.to_string();
        }
        (2..).map(|n| format!("{base} {n}")).find(|n| self.check_new_name(n).is_ok()).unwrap()
    }

    /// Rename an item. Returns its new id.
    pub fn rename(&self, id: &str, new_name: &str) -> Result<String, StoreError> {
        let mut item = self.load(id)?;
        let new_id = slug(new_name);
        if new_id.is_empty() {
            return Err(StoreError::EmptyName { kind: T::KIND });
        }
        if new_id != id && self.exists(&new_id) {
            return Err(StoreError::NameTaken { kind: T::KIND, name: new_name.trim().to_string() });
        }
        item.set_name(new_name.trim().to_string());
        self.save(&new_id, &item)?;
        if new_id != id {
            fs::remove_file(self.path(id))?;
        }
        Ok(new_id)
    }

    pub fn delete(&self, id: &str) -> Result<(), StoreError> {
        fs::remove_file(self.path(id))?;
        Ok(())
    }

    /// Store `item` (e.g. read from a file elsewhere), renamed to `name` if given, replacing
    /// any stored item with the same name if `replace`. Returns the new id, or `NameTaken` so
    /// the caller can ask to rename or replace.
    pub fn add(&self, mut item: T, name: Option<&str>, replace: bool) -> Result<String, StoreError> {
        if let Some(name) = name {
            item.set_name(name.trim().to_string());
        }
        if replace {
            let id = slug(item.name());
            if id.is_empty() {
                return Err(StoreError::EmptyName { kind: T::KIND });
            }
            self.save(&id, &item)?;
            return Ok(id);
        }
        self.create(&item)
    }

    /// Import a file in TinCan's own format; see [`Store::add`].
    pub fn import(&self, path: &Path, name: Option<&str>, replace: bool) -> Result<String, StoreError> {
        self.add(T::read(path)?, name, replace)
    }

    pub fn export(&self, id: &str, path: &Path) -> Result<(), StoreError> {
        fs::copy(self.path(id), path)?;
        Ok(())
    }
}
