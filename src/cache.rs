#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "cache/unix.rs"]
mod storage;
#[cfg(windows)]
#[path = "cache/windows.rs"]
mod storage;
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
#[path = "cache/unsupported.rs"]
mod storage;

use crate::{
    cli::{Rule, RuleFlags},
    config::EffectiveConfig,
    runner::{Declaration, Diagnostic, Lines},
};
use pysculpt::{ClassCategory, ModuleCategory, Span};
use serde::{Deserialize, Serialize, Serializer};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    env,
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use storage::Directory;

const NAMESPACE: &str = ".pysculpt-check-cache";
const STAGING: &str = "pending";
const OWNER: &str = "pysculpt-owner";
const CLEAN: &str = "clean.entry";
const CLEAN_LIMIT: usize = 8192;
const CLEAN_BYTES: usize = 8 + 32 + CLEAN_LIMIT * 32;
const SLOTS: u16 = 16_384;
const MAX_ENTRY: usize = 32 * 1024;
const MAGIC: &[u8; 8] = b"PSCCHK01";
const HEADER: usize = MAGIC.len() + 2 * blake3::OUT_LEN;

fn location(override_dir: Option<&Path>) -> io::Result<PathBuf> {
    if let Some(path) = override_dir {
        return std::path::absolute(path);
    }
    let absolute_env = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let path = if cfg!(target_os = "macos") {
        absolute_env("HOME").map(|path| path.join("Library/Caches/pysculpt"))
    } else if cfg!(target_os = "linux") {
        absolute_env("XDG_CACHE_HOME")
            .map(|path| path.join("pysculpt"))
            .or_else(|| absolute_env("HOME").map(|path| path.join(".cache/pysculpt")))
    } else if cfg!(windows) {
        absolute_env("LOCALAPPDATA").map(|path| path.join("pysculpt").join("cache"))
    } else {
        None
    };
    path.ok_or_else(|| io::Error::other("No user cache directory is available"))
}

pub(crate) fn clean(override_dir: Option<&Path>) -> io::Result<()> {
    match location(override_dir).and_then(|path| Directory::open(&path, false)) {
        Ok(directory) => directory.clean(),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::Unsupported
            ) =>
        {
            Ok(())
        }
        Err(error) => Err(error),
    }
}

pub(crate) enum Hit<'a> {
    Clean,
    Violations {
        records: Vec<Diagnostic>,
        lines: Lines<'a>,
    },
}

pub(crate) struct Cache {
    directory: Directory,
    identity: blake3::Hasher,
    destination: Cell<Option<u16>>,
    clean: RefCell<BTreeSet<[u8; 32]>>,
    clean_dirty: Cell<bool>,
}

impl Cache {
    pub(crate) fn open(override_dir: Option<&Path>, config: &EffectiveConfig) -> Option<Self> {
        let path = location(override_dir).ok()?;
        let directory = match Directory::open(&path, true) {
            Ok(directory) => directory,
            Err(error) => {
                #[cfg(test)]
                eprintln!("Cache initialization at {path:?} failed: {error}");
                let _ = error;
                return None;
            }
        };
        // Hash the linked executable itself, including dependencies and build options.
        let mut executable = blake3::Hasher::new();
        executable
            .update_reader(File::open(env::current_exe().ok()?).ok()?)
            .ok()?;
        let identity = Self::identity(config, executable.finalize())?;
        let clean = read_clean(directory.read(CLEAN).ok());
        Some(Self {
            clean: RefCell::new(clean),
            clean_dirty: Cell::new(false),
            directory,
            identity,
            destination: Cell::new(None),
        })
    }

    fn identity(config: &EffectiveConfig, executable: blake3::Hash) -> Option<blake3::Hasher> {
        let mut identity = blake3::Hasher::new();
        identity.update(MAGIC).update(executable.as_bytes());
        for &category in ModuleCategory::ALL {
            identity.update(&[u8::try_from(config.order.module.priority(category)).ok()?]);
        }
        for &category in ClassCategory::ALL {
            identity.update(&[u8::try_from(config.order.class.priority(category)).ok()?]);
        }
        for rule in Rule::ALL {
            identity.update(&[u8::from(config.rules.contains(&rule))]);
        }
        Some(identity)
    }

    pub(crate) fn key(&self, path: &Path, bytes: &[u8], ignored: RuleFlags) -> blake3::Hash {
        let path = path.as_os_str().as_encoded_bytes();
        self.identity
            .clone()
            .update(&(path.len() as u64).to_le_bytes())
            .update(path)
            .update(&ignored.map(u8::from))
            .update(bytes)
            .finalize()
    }

    pub(crate) fn load<'a>(
        &self,
        key: blake3::Hash,
        bytes: &'a [u8],
        config: &EffectiveConfig,
    ) -> Option<Hit<'a>> {
        if self.clean.borrow().contains(key.as_bytes()) {
            std::str::from_utf8(bytes).ok()?;
            return Some(Hit::Clean);
        }
        let primary = slot(key);
        self.destination.set(Some(primary));
        for offset in 0..4 {
            let index = (primary + offset) % SLOTS;
            let file = match self.directory.read(&format!("{index:04x}.entry")) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    self.destination.set(Some(index));
                    return None;
                }
                Err(_) => return None,
            };
            let size = usize::try_from(file.metadata().ok()?.len()).ok()?;
            if !(HEADER..=MAX_ENTRY).contains(&size) {
                self.destination.set(Some(index));
                return None;
            }
            let mut data = Vec::with_capacity(size);
            file.take(MAX_ENTRY as u64 + 1)
                .read_to_end(&mut data)
                .ok()?;
            if data.len() != size || !data.starts_with(MAGIC) {
                self.destination.set(Some(index));
                return None;
            }
            let (header, payload) = data.split_at(HEADER);
            if &header[MAGIC.len()..HEADER - blake3::OUT_LEN] != key.as_bytes() {
                continue;
            }
            self.destination.set(Some(index));
            if &header[HEADER - blake3::OUT_LEN..] != checksum(key, payload).as_bytes() {
                return None;
            }
            return Self::decode(bytes, config, payload);
        }
        None
    }

    fn decode<'a>(bytes: &'a [u8], config: &EffectiveConfig, payload: &[u8]) -> Option<Hit<'a>> {
        let text = std::str::from_utf8(bytes).ok()?;
        let rows: Vec<Row<String>> = serde_json::from_slice(payload).ok()?;
        if rows.is_empty() {
            return Some(Hit::Clean);
        }
        let lines = Lines::new(text);
        let records = rows
            .into_iter()
            .map(|row| row.restore(text, &lines, config))
            .collect::<Option<_>>()?;
        Some(Hit::Violations { records, lines })
    }

    pub(crate) fn store(&self, key: blake3::Hash, reports: &[Diagnostic]) {
        if reports.is_empty() {
            let mut clean = self.clean.borrow_mut();
            if clean.insert(*key.as_bytes()) {
                while clean.len() > CLEAN_LIMIT {
                    clean.pop_first();
                }
                self.clean_dirty.set(true);
            }
            return;
        }
        let mut payload = EntryBuffer(Vec::new());
        let mut serializer = serde_json::Serializer::new(&mut payload);
        if serializer
            .collect_seq(reports.iter().map(Row::from))
            .is_err()
        {
            return;
        }
        let mut header = [0; HEADER];
        header[..MAGIC.len()].copy_from_slice(MAGIC);
        header[MAGIC.len()..HEADER - blake3::OUT_LEN].copy_from_slice(key.as_bytes());
        header[HEADER - blake3::OUT_LEN..].copy_from_slice(checksum(key, &payload.0).as_bytes());
        let index = self.destination.take().unwrap_or_else(|| slot(key));
        let _ = self
            .directory
            .write(&format!("{index:04x}.entry"), &header, &payload.0);
    }
}

impl Drop for Cache {
    fn drop(&mut self) {
        if self.clean_dirty.get() {
            let payload: Vec<u8> = self.clean.get_mut().iter().flatten().copied().collect();
            let _ = self.directory.write(CLEAN, &[], &payload);
        }
    }
}

fn read_clean(file: Option<File>) -> BTreeSet<[u8; 32]> {
    let Some(file) = file else {
        return BTreeSet::new();
    };
    let mut bytes = Vec::new();
    if file
        .take(CLEAN_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() < 40
        || bytes.len() > CLEAN_BYTES
        || !bytes.starts_with(b"PSCZERO1")
        || !(bytes.len() - 40).is_multiple_of(32)
        || bytes[8..40] != *blake3::hash(&bytes[40..]).as_bytes()
    {
        return BTreeSet::new();
    }
    bytes[40..].as_chunks::<32>().0.iter().copied().collect()
}

// Called under the platform writer lock to retain concurrent writers' clean results.
fn merge_clean(file: Option<File>, additions: &[u8]) -> Vec<u8> {
    let mut keys = read_clean(file);
    keys.extend(additions.as_chunks::<32>().0.iter().copied());
    while keys.len() > CLEAN_LIMIT {
        keys.pop_first();
    }
    let payload: Vec<u8> = keys.iter().flatten().copied().collect();
    let mut bytes = Vec::with_capacity(40 + payload.len());
    bytes.extend_from_slice(b"PSCZERO1");
    bytes.extend_from_slice(blake3::hash(&payload).as_bytes());
    bytes.extend_from_slice(&payload);
    bytes
}

fn slot(key: blake3::Hash) -> u16 {
    let bytes = key.as_bytes();
    u16::from_le_bytes([bytes[0], bytes[1]]) % SLOTS
}

fn checksum(key: blake3::Hash, payload: &[u8]) -> blake3::Hash {
    blake3::Hasher::new()
        .update(key.as_bytes())
        .update(payload)
        .finalize()
}

struct EntryBuffer(Vec<u8>);

impl Write for EntryBuffer {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.len() > MAX_ENTRY - HEADER - self.0.len() {
            return Err(io::Error::other("Cache entry too large"));
        }
        self.0.write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row<S> {
    rule: S,
    scope: Option<S>,
    offending: Item<S>,
    preceding: Item<S>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Item<S> {
    category: S,
    name: Option<S>,
    range: Span,
}

impl<'a> From<&'a Diagnostic> for Row<&'a str> {
    fn from(record: &'a Diagnostic) -> Self {
        Self {
            rule: record.rule,
            scope: record.scope.as_deref(),
            offending: Item::from(&record.offending),
            preceding: Item::from(&record.preceding),
        }
    }
}

impl<'a> From<&'a Declaration> for Item<&'a str> {
    fn from(declaration: &'a Declaration) -> Self {
        Self {
            category: declaration.category,
            name: declaration.named.then_some(&declaration.name),
            range: declaration.range.clone(),
        }
    }
}

fn identifier(value: &str) -> bool {
    let mut chars = value.chars();
    chars
        .next()
        .is_some_and(|c| c == '_' || unicode_ident::is_xid_start(c))
        && chars.all(unicode_ident::is_xid_continue)
}

impl Row<String> {
    fn restore(
        self,
        text: &str,
        lines: &Lines<'_>,
        config: &EffectiveConfig,
    ) -> Option<Diagnostic> {
        let rule = Rule::parse(&self.rule)?;
        if !config.rules.contains(&rule) || self.preceding.range.end > self.offending.range.start {
            return None;
        }
        let category = |key: &str| match rule {
            Rule::Psc001 => ClassCategory::ALL
                .iter()
                .find(|c| c.key() == key)
                .map(|c| (c.key(), config.order.class.priority(*c))),
            Rule::Psc002 => ModuleCategory::ALL
                .iter()
                .find(|c| c.key() == key)
                .map(|c| (c.key(), config.order.module.priority(*c))),
        };
        match (&self.scope, rule) {
            (Some(scope), Rule::Psc001) if scope.split('.').all(identifier) => (),
            (None, Rule::Psc002) => (),
            _ => return None,
        }
        let (offending, rank) = category(&self.offending.category)?;
        let (preceding, prior_rank) = category(&self.preceding.category)?;
        if rank >= prior_rank {
            return None;
        }
        Some(Diagnostic {
            // The runner adds paths one at a time while charging the report budget.
            path: PathBuf::new(),
            rule: rule.metadata().id,
            scope: self.scope,
            excerpt: None,
            offending: self.offending.restore(text, lines, offending)?,
            preceding: self.preceding.restore(text, lines, preceding)?,
        })
    }
}

impl Item<String> {
    fn restore(self, text: &str, lines: &Lines<'_>, category: &'static str) -> Option<Declaration> {
        if self.range.is_empty()
            || text.get(self.range.clone()).is_none()
            || self.name.as_deref().is_some_and(|name| {
                if category == "imports" {
                    name != "*" && !name.split('.').all(identifier)
                } else {
                    !identifier(name)
                }
            })
        {
            return None;
        }
        Some(lines.declaration_at(category, self.name, self.range))
    }
}

#[cfg(test)]
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
mod tests {
    use super::*;

    #[test]
    fn clean_publication_merges_concurrent_snapshots_and_enforces_capacity() {
        let base = tempfile::tempdir().unwrap();
        let base = base.path().canonicalize().unwrap();
        let config = crate::config::resolve(&base, None, None, None)
            .ok()
            .unwrap();
        let first = Cache::open(Some(&base), &config).unwrap();
        let second = Cache::open(Some(&base), &config).unwrap();
        let a = blake3::hash(b"a");
        let b = blake3::hash(b"b");
        first.store(a, &[]);
        second.store(b, &[]);
        drop(first);
        drop(second);
        let cache = Cache::open(Some(&base), &config).unwrap();
        assert!(cache.load(a, b"x = 1", &config).is_some());
        assert!(cache.load(b, b"x = 1", &config).is_some());
        for i in 0..CLEAN_LIMIT + 10 {
            cache.store(blake3::hash(&i.to_le_bytes()), &[]);
        }
        assert_eq!(cache.clean.borrow().len(), CLEAN_LIMIT);
        drop(cache);
        assert!(
            std::fs::metadata(base.join(NAMESPACE).join(CLEAN))
                .unwrap()
                .len()
                <= CLEAN_BYTES as u64
        );
    }

    #[test]
    fn clean_results_share_one_bounded_index() {
        let base = tempfile::tempdir().unwrap();
        let base = base.path().canonicalize().unwrap();
        let config = crate::config::resolve(&base, None, None, None)
            .ok()
            .unwrap();
        let cache = Cache::open(Some(&base), &config).unwrap();
        let keys: Vec<_> = (0..4)
            .map(|value| {
                let mut bytes = [0; 32];
                bytes[2] = value;
                blake3::Hash::from_bytes(bytes)
            })
            .collect();
        for &key in &keys {
            assert!(cache.load(key, b"x = 1", &config).is_none());
            cache.store(key, &[]);
        }
        for &key in &keys {
            assert!(matches!(
                cache.load(key, b"x = 1", &config),
                Some(Hit::Clean)
            ));
        }
        drop(cache);
        let entries = std::fs::read_dir(base.join(NAMESPACE))
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == "entry")
            })
            .count();
        assert_eq!(entries, 1);
    }

    #[test]
    fn equal_package_versions_with_different_analyzer_digests_miss() {
        let base = tempfile::tempdir().unwrap();
        let base = base.path().canonicalize().unwrap();
        let config = crate::config::resolve(&base, None, None, None)
            .ok()
            .unwrap();
        let mut cache = Cache {
            directory: Directory::open(&base, true).unwrap(),
            identity: Cache::identity(&config, blake3::hash(b"analyzer A")).unwrap(),
            destination: Cell::new(None),
            clean: RefCell::new(BTreeSet::new()),
            clean_dirty: Cell::new(false),
        };
        let path = base.join("test.py");
        let bytes = b"x = 1\n";
        let key = cache.key(&path, bytes, RuleFlags::default());
        cache.store(key, &[]);
        assert!(cache.load(key, bytes, &config).is_some());
        cache.identity = Cache::identity(&config, blake3::hash(b"analyzer B")).unwrap();
        let changed = cache.key(&path, bytes, RuleFlags::default());
        assert!(cache.load(changed, bytes, &config).is_none());
    }

    #[test]
    fn entry_buffer_accepts_exact_capacity_and_rejects_overflow() {
        let capacity = 32 * 1024 - HEADER;
        for size in [capacity - 1, capacity, capacity + 1] {
            let mut buffer = EntryBuffer(Vec::new());
            assert_eq!(buffer.write_all(&vec![0; size]).is_ok(), size <= capacity);
            if size <= capacity {
                assert_eq!(buffer.0.len(), size);
                assert!(buffer.write_all(&[0, 0]).is_err());
                assert_eq!(buffer.0.len(), size);
            }
        }
        let mut buffer = EntryBuffer(Vec::new());
        buffer.write_all(&vec![0; capacity - 1]).unwrap();
        buffer.write_all(&[1]).unwrap();
        assert!(buffer.write_all(&[2]).is_err());
        assert_eq!(buffer.0.len(), capacity);
    }

    fn clean_file(bytes: &[u8]) -> File {
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(bytes).unwrap();
        use std::io::{Seek, SeekFrom};
        file.seek(SeekFrom::Start(0)).unwrap();
        file
    }

    #[test]
    fn clean_index_accepts_capacity_and_rejects_oversized_or_partial_records() {
        for count in [8191usize, 8192, 8193] {
            let mut payload = Vec::new();
            for i in 0..count {
                let mut key = [0; 32];
                key[..8].copy_from_slice(&(i as u64).to_le_bytes());
                payload.extend_from_slice(&key);
            }
            // Construct the on-disk format independently of merge_clean.
            let mut bytes = b"PSCZERO1".to_vec();
            bytes.extend_from_slice(blake3::hash(&payload).as_bytes());
            bytes.extend_from_slice(&payload);
            let keys = read_clean(Some(clean_file(&bytes)));
            assert_eq!(keys.len(), if count <= 8192 { count } else { 0 });
            if count == 8192 {
                bytes.extend_from_slice(&[0; 32]);
                assert!(read_clean(Some(clean_file(&bytes))).is_empty());
            }
        }
        for size in [0, 7, 8, 39, 41, 71] {
            assert!(read_clean(Some(clean_file(&vec![0; size]))).is_empty());
        }
        for size in 8..40 {
            let mut short = b"PSCZERO1".to_vec();
            short.resize(size, 0);
            assert!(read_clean(Some(clean_file(&short))).is_empty());
        }
        let valid = merge_clean(None, &[7; 32]);
        for position in [0, 8, 40] {
            let mut corrupted = valid.clone();
            corrupted[position] ^= 1;
            assert!(read_clean(Some(clean_file(&corrupted))).is_empty());
        }
    }

    #[test]
    fn clean_merge_retains_exact_capacity_and_evicts_only_overflow() {
        let mut additions = Vec::new();
        for i in 0..8193u64 {
            let mut key = [0; 32];
            key[..8].copy_from_slice(&i.to_be_bytes());
            additions.extend_from_slice(&key);
            if i >= 8190 {
                let bytes = merge_clean(None, &additions);
                let keys = read_clean(Some(clean_file(&bytes)));
                assert_eq!(keys.len(), ((i + 1) as usize).min(8192));
                assert_eq!(
                    keys.first().unwrap()[..8],
                    (i.saturating_sub(8191)).to_be_bytes()
                );
                assert_eq!(keys.last().unwrap()[..8], i.to_be_bytes());
            }
        }
    }

    fn violation_row() -> Row<String> {
        Row {
            rule: "PSC001".into(),
            scope: Some("Container.Nested".into()),
            preceding: Item {
                category: "private-methods".into(),
                name: Some("__hidden".into()),
                range: 0..1,
            },
            offending: Item {
                category: "public-methods".into(),
                name: Some("visible".into()),
                range: 2..3,
            },
        }
    }

    #[test]
    fn invalid_cached_diagnostics_fall_back_instead_of_becoming_hits() {
        let base = tempfile::tempdir().unwrap();
        let config = crate::config::resolve(base.path(), None, None, None)
            .ok()
            .unwrap();
        let text = "a b é";
        let payload = |row| serde_json::to_vec(&vec![row]).unwrap();
        assert!(matches!(
            Cache::decode(text.as_bytes(), &config, &payload(violation_row())),
            Some(Hit::Violations { .. })
        ));
        let mut adjacent = violation_row();
        adjacent.preceding.range = 0..2;
        assert!(Cache::decode(text.as_bytes(), &config, &payload(adjacent)).is_some());
        for name in ["*", "package.child", "éclair"] {
            let item = Item {
                category: "imports".to_owned(),
                name: Some(name.into()),
                range: 0..1,
            };
            assert!(item.restore(text, &Lines::new(text), "imports").is_some());
        }
        for scope in [
            "",
            ".Nested",
            "Container.",
            "A..B",
            "1Invalid",
            "A.bad-name",
        ] {
            let mut row = violation_row();
            row.scope = Some(scope.into());
            assert!(
                Cache::decode(text.as_bytes(), &config, &payload(row)).is_none(),
                "{scope}"
            );
        }
        for range in [0..0, 0..3, 3..4, 4..5, 6..7] {
            let mut row = violation_row();
            row.preceding.range = range;
            assert!(Cache::decode(text.as_bytes(), &config, &payload(row)).is_none());
        }
        for name in ["", "1bad", "bad-name", "bad.name", "*"] {
            let mut row = violation_row();
            row.offending.name = Some(name.into());
            assert!(Cache::decode(text.as_bytes(), &config, &payload(row)).is_none());
        }
    }

    #[test]
    fn distinct_slots_and_four_colliding_entries_remain_reusable() {
        for primary in [None, Some(0u16), Some(0x3fff)] {
            let root = tempfile::tempdir().unwrap();
            let base = root.path().canonicalize().unwrap();
            let config = crate::config::resolve(&base, None, None, None)
                .ok()
                .unwrap();
            let cache = Cache::open(Some(&base), &config).unwrap();
            let text = "a b";
            let lines = Lines::new(text);
            let record = violation_row().restore(text, &lines, &config).unwrap();
            let keys: Vec<_> = (0..if primary.is_some() { 4u8 } else { 6u8 })
                .map(|i| {
                    let mut key = [0; 32];
                    key[..2].copy_from_slice(&primary.unwrap_or(u16::from(i) * 10).to_le_bytes());
                    key[2] = i;
                    blake3::Hash::from_bytes(key)
                })
                .collect();
            for &key in &keys {
                assert!(cache.load(key, text.as_bytes(), &config).is_none());
                cache.store(key, std::slice::from_ref(&record));
            }
            for &key in &keys {
                assert!(matches!(
                    cache.load(key, text.as_bytes(), &config),
                    Some(Hit::Violations { .. })
                ));
            }
        }
    }
}
