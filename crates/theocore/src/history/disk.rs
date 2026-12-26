use super::*;
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use serde::de::DeserializeOwned;
use std::collections::VecDeque;

pub(super) fn digest(text: impl AsRef<[u8]>) -> String {
    state::hex(Sha256::digest(text))
}

pub(super) fn serial(id: &str) -> Option<u64> {
    let (n, salt) = id.split_once('-')?;
    (n.len() >= 6
        && n.bytes().all(|b| b.is_ascii_digit())
        && salt.len() == 8
        && salt.bytes().all(|b| b.is_ascii_hexdigit()))
    .then(|| n.parse().ok())
    .flatten()
}

pub(super) fn decode<T: DeserializeOwned>(path: &Path, kind: &str) -> Result<T> {
    local(path)?;
    let data = fs::read(path).at(path)?;
    let bad = || Error::Corrupt(path.display().to_string());
    let split = data.iter().position(|&b| b == b'\n').ok_or_else(bad)?;
    let header = std::str::from_utf8(&data[..split]).map_err(|_| bad())?;
    let body = &data[split + 1..];
    let mut words = header.split_whitespace();
    if words.next() != Some("theo-history") {
        return Err(bad());
    }
    match words.next().and_then(|v| v.parse::<u64>().ok()) {
        Some(1) => (),
        Some(2..) => return Err(Error::Newer(path.display().to_string())),
        _ => return Err(bad()),
    }
    if words.next() != Some(kind)
        || words.next() != Some(format!("sha256:{}", digest(body)).as_str())
        || words.next().is_some()
    {
        return Err(bad());
    }
    let mut raw = Vec::new();
    ZlibDecoder::new(body)
        .read_to_end(&mut raw)
        .map_err(|_| bad())?;
    serde_json::from_slice(&raw).map_err(|_| bad())
}

pub(super) fn encode(kind: &str, value: &impl Serialize) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    serde_json::to_writer(&mut encoder, value).unwrap();
    let body = encoder.finish().unwrap();
    let mut data = format!("theo-history 1 {kind} sha256:{}\n", digest(&body)).into_bytes();
    data.extend(body);
    data
}

pub(super) fn put(dir: &Path, name: &str, data: &[u8]) -> Result<()> {
    let path = dir.join(name);
    let old = if local(&path)?.is_some() {
        Some(fs::read(&path).at(&path)?)
    } else {
        None
    };
    if old.as_deref() != Some(data) {
        replace_file(&path, old.as_deref(), data)?
    }
    Ok(())
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Labels {
    format: u64,
    pub points: Files,
    pub branches: BTreeMap<String, serde_json::Value>,
    #[serde(flatten)]
    extra: BTreeMap<String, serde_json::Value>,
}

fn labels(path: &Path) -> Result<Option<Labels>> {
    if local(path)?.is_none() {
        return Ok(None);
    }
    let data = fs::read(path).at(path)?;
    let bad = || Error::Corrupt(path.display().to_string());
    let value: serde_json::Value = serde_json::from_slice(&data).map_err(|_| bad())?;
    match value["format"].as_u64() {
        Some(1) => {
            let labels: Labels = serde_json::from_value(value).map_err(|_| bad())?;
            if labels.branches.values().any(|l| {
                !l.is_object()
                    || !(l["name"].is_string() || l["name"].is_null())
                    || !(l["deleted"].is_u64() || l["deleted"].is_null())
            }) {
                return Err(bad());
            }
            Ok(Some(labels))
        }
        Some(2..) => Err(Error::Newer(path.display().to_string())),
        _ => Err(bad()),
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Catalog {
    pub points: Vec<Point>,
    pub packs: Files,
    pub broken: BTreeSet<String>,
    pub last: u64,
    #[serde(default)]
    pub intent: Option<Point>,
    inventory: BTreeMap<String, (u64, u128)>,
}

#[derive(Default)]
pub(super) struct Disk {
    pub catalog: Catalog,
    pub labels: Labels,
    pub warning: Option<Error>,
    pub newer: Option<String>,
    pub damaged_labels: bool,
    pub broken_parents: BTreeSet<String>,
    pub rebuilt: bool,
    cache: VecDeque<(String, Arc<Files>)>,
}

impl Disk {
    pub fn scan(dir: &Path, fresh: bool) -> Result<Self> {
        local(
            dir.parent()
                .ok_or_else(|| Error::Invalid(dir.display().to_string()))?,
        )?;
        local(dir)?;
        let mut d = Self::default();
        let mut inventory = BTreeMap::new();
        for e in fs::read_dir(dir).at(dir)? {
            let e = e.at(dir)?;
            let Ok(name) = e.file_name().into_string() else {
                continue;
            };
            let Some((id, "point" | "pack")) = name.rsplit_once('.') else {
                continue;
            };
            let Some(n) = serial(id) else { continue };
            d.catalog.last = d.catalog.last.max(n);
            let m = e.path().symlink_metadata().at(dir)?;
            let time = m
                .modified()
                .at(dir)?
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            inventory.insert(name, (m.len(), time));
        }
        let primary = labels(&dir.join("labels"));
        let backup = labels(&dir.join("labels.old"));
        for result in [&primary, &backup] {
            if let Err(Error::Newer(n)) = result {
                d.newer = Some(n.clone())
            }
        }
        d.labels = match primary {
            Ok(Some(l)) => l,
            other => {
                d.damaged_labels = other.is_err();
                d.warning = other.err();
                backup.ok().flatten().unwrap_or(Labels {
                    format: 1,
                    ..Labels::default()
                })
            }
        };
        let index = dir.join("index");
        let cached = decode::<Catalog>(&index, "index");
        if let Err(Error::Newer(n)) = &cached {
            d.newer = Some(n.clone())
        }
        if let Ok(c) = &cached {
            d.catalog.intent = c.intent.clone();
            d.catalog.last = d.catalog.last.max(c.last);
        }
        if !fresh
            && let Ok(c) = cached
            && c.inventory == inventory
            && c.broken.is_empty()
            && c.last >= d.catalog.last
            && c.points.iter().all(|p| serial(&p.id).is_some())
            && c.packs.values().all(|id| serial(id).is_some())
        {
            d.catalog = c;
            d.catalog.points.sort_by(chronological);
            return Ok(d);
        }
        d.rebuilt = true;
        for name in inventory.keys() {
            let (id, kind) = name.rsplit_once('.').unwrap();
            let path = dir.join(name);
            let result = if kind == "point" {
                decode::<Point>(&path, kind).and_then(|p| {
                    if p.id != id || serial(&p.branch).is_none() {
                        d.broken_parents.extend(p.parent);
                        return Err(Error::Corrupt(name.clone()));
                    }
                    d.catalog.points.push(p);
                    Ok(())
                })
            } else {
                pack(&path).map(|files| {
                    for hash in files.into_keys() {
                        d.catalog.packs.insert(hash, id.into());
                    }
                })
            };
            if let Err(e) = result {
                if kind == "point" {
                    d.catalog.broken.insert(id.into());
                }
                if let Error::Newer(n) = &e {
                    d.newer = Some(n.clone());
                }
                d.warning = Some(e);
            }
        }
        d.catalog.points.sort_by(chronological);
        d.catalog.inventory = inventory;
        Ok(d)
    }

    pub fn writable(&self) -> Result<()> {
        if let Some(n) = &self.newer {
            return Err(Error::Newer(n.clone()));
        }
        Ok(())
    }

    pub fn index(&self, dir: &Path) -> Result<()> {
        self.writable()?;
        // 自動記録で比較するのは各案の末尾だけ。過去の全ファイル表を毎回書き直さない。
        let mut seen = BTreeSet::new();
        let mut points = Vec::new();
        for p in self.catalog.points.iter().rev() {
            if seen.insert(&p.branch) {
                points.push(p.clone());
            }
        }
        points.reverse();
        let copy = Catalog {
            points,
            packs: self.catalog.packs.clone(),
            broken: self.catalog.broken.clone(),
            last: self.catalog.last,
            inventory: self.catalog.inventory.clone(),
            intent: self.catalog.intent.clone(),
        };
        put(dir, "index", &encode("index", &copy))
    }

    pub fn add(
        &mut self,
        dir: &Path,
        name: String,
        kind: &str,
        value: &impl Serialize,
    ) -> Result<()> {
        let path = dir.join(&name);
        replace_file(&path, None, &encode(kind, value))?;
        let m = fs::metadata(&path).at(&path)?;
        self.catalog.inventory.insert(
            name,
            (
                m.len(),
                m.modified()
                    .at(&path)?
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos(),
            ),
        );
        Ok(())
    }

    pub fn next(&mut self) -> Result<String> {
        use std::hash::{BuildHasher, RandomState};
        self.catalog.last = self
            .catalog
            .last
            .checked_add(1)
            .ok_or_else(|| Error::Invalid("id".into()))?;
        let salt = RandomState::new().hash_one(self.catalog.last) as u32;
        Ok(format!("{:06}-{salt:08x}", self.catalog.last))
    }

    pub fn label(&mut self, dir: &Path, id: &str, name: Option<String>) -> Result<()> {
        self.writable()?;
        if !self.catalog.inventory.contains_key(&format!("{id}.point")) {
            return Err(Error::Unknown(id.into()));
        }
        self.write_label(dir, id, name)
    }
    pub(super) fn write_label(&mut self, dir: &Path, id: &str, name: Option<String>) -> Result<()> {
        if let Some(name) = name {
            self.labels.points.insert(id.into(), name);
        } else {
            self.labels.points.remove(id);
        }
        self.write_labels(dir)
    }
    pub(super) fn write_labels(&self, dir: &Path) -> Result<()> {
        if self.damaged_labels && local(&dir.join("labels.old"))?.is_none() {
            return Err(Error::Corrupt("labels".into()));
        }
        local(&dir.join("labels"))?;
        if !self.damaged_labels
            && let Some(old) = optional(&dir.join("labels"))?
        {
            put(dir, "labels.old", old.as_bytes())?;
        }
        put(dir, "labels", json(&self.labels).as_bytes())
    }

    pub fn get(&mut self, dir: &Path, id: &str, names: Option<&BTreeSet<String>>) -> Result<Files> {
        let p = self
            .catalog
            .points
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| {
                if self.catalog.broken.contains(id) {
                    Error::Corrupt(id.into())
                } else {
                    Error::Unknown(id.into())
                }
            })?;
        let mut groups: BTreeMap<&str, Vec<(&String, &String)>> = BTreeMap::new();
        for (name, hash) in &p.files {
            if names.is_none_or(|s| s.contains(name)) {
                let key = self
                    .catalog
                    .packs
                    .get(hash)
                    .ok_or_else(|| Error::Corrupt(id.into()))?;
                groups.entry(key).or_default().push((name, hash));
            }
        }
        let mut out = Files::new();
        for (key, entries) in groups {
            let files = if let Some(i) = self.cache.iter().position(|(k, _)| k == key) {
                self.cache.remove(i).unwrap().1
            } else {
                Arc::new(pack(&dir.join(format!("{key}.pack")))?)
            };
            for (name, hash) in entries {
                out.insert(
                    name.clone(),
                    files
                        .get(hash)
                        .ok_or_else(|| Error::Corrupt(id.into()))?
                        .clone(),
                );
            }
            self.cache.push_front((key.into(), files));
            self.cache.truncate(16);
        }
        Ok(out)
    }
}

pub(super) fn pack(path: &Path) -> Result<Files> {
    let f: Files = decode(path, "pack")?;
    if f.iter().any(|(h, v)| digest(v) != *h) {
        return Err(Error::Corrupt(path.display().to_string()));
    }
    Ok(f)
}
