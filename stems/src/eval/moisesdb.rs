//! MoisesDB (Moises / Music.AI, CC BY-NC-SA 4.0, research use): 240 songs, each instrument on tracks of its own.
//! A song is a folder `<provider>/<uuid>/` with a `data.json` listing its stems (`vocals`, `bass`, `drums`, `guitar`,
//! `piano`, ...) and each stem's tracks (`trackType`: "lead male singer", "background vocals", ...), stored as
//! `<stem>/<track id>.<extension>`. Read from the downloaded zip in place (it is 83 GB) or from the folder it unpacks
//! to (after the dataset's own loader, `moises-ai/moises-db` `moisesdb/track.py`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::metrics::add;
use super::track::Track;
use crate::audio::decode_bytes;
use crate::mdx::minus;
use crate::types::{Error, Stem, Stereo};

/// Track types that are the lead voice; every other vocal track (background vocals, choir...) is backing.
const LEAD: [&str; 2] = ["lead male singer", "lead female singer"];

/// The dataset, opened.
pub enum Moises {
    Zip(RefCell<zip::ZipArchive<File>>),
    Folder(PathBuf),
}

/// One song: its folder inside the dataset, with a trailing `/`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MoisesSong(pub String);

fn zip_error(e: zip::result::ZipError) -> Error {
    Error::Tool(format!("zip: {e}"))
}

impl Moises {
    /// `path`: the zip, or the folder it unpacked to.
    pub fn open(path: &Path) -> Result<Moises, Error> {
        match path.is_dir() {
            true => Ok(Moises::Folder(path.to_path_buf())),
            false => Ok(Moises::Zip(RefCell::new(
                zip::ZipArchive::new(File::open(path)?).map_err(zip_error)?,
            ))),
        }
    }

    /// Every song (a folder holding a `data.json`), sorted.
    pub fn songs(&self) -> Vec<MoisesSong> {
        let mut found: Vec<MoisesSong> = self
            .names()
            .into_iter()
            .filter_map(|name| name.strip_suffix("data.json").map(str::to_string))
            .filter(|dir| dir.is_empty() || dir.ends_with('/'))
            .map(MoisesSong)
            .collect();
        found.sort();
        found
    }

    /// Every file name, `/`-separated, relative to the dataset.
    fn names(&self) -> Vec<String> {
        match self {
            Moises::Zip(archive) => archive
                .borrow()
                .file_names()
                .filter_map(|n| n.ok().map(|n| n.into_owned()))
                .collect(),
            Moises::Folder(root) => {
                let mut out = Vec::new();
                walk(root, root, &mut out);
                out
            }
        }
    }

    fn read(&self, name: &str) -> Result<Vec<u8>, Error> {
        match self {
            Moises::Zip(archive) => {
                let mut archive = archive.borrow_mut();
                let mut file = archive.by_name(name).map_err(zip_error)?;
                let mut bytes = Vec::with_capacity(file.size() as usize);
                file.read_to_end(&mut bytes)?;
                Ok(bytes)
            }
            Moises::Folder(root) => Ok(std::fs::read(root.join(name))?),
        }
    }

    /// The song's mix (all its stems added) and real stems: vocals, lead, backing, music, drums, bass, guitar, piano
    /// and other (the music without drums and bass).
    pub fn load(&self, song: &MoisesSong) -> Result<Track, Error> {
        let dir = &song.0;
        let data: Value = serde_json::from_slice(&self.read(&format!("{dir}data.json"))?)
            .map_err(|e| Error::Tool(format!("{dir}data.json: {e}")))?;
        let name = match (data["artist"].as_str(), data["song"].as_str()) {
            (Some(artist), Some(title)) => format!("{artist} - {title}"),
            _ => dir.trim_end_matches('/').to_string(),
        };
        // Every track, by its stem; the vocal tracks also by lead or not
        let mut stems: BTreeMap<String, Stereo> = BTreeMap::new();
        let mut lead: Stereo = [Vec::new(), Vec::new()];
        for stem in data["stems"].as_array().into_iter().flatten() {
            let stem_name = stem["stemName"].as_str().unwrap_or_default();
            for track in stem["tracks"].as_array().into_iter().flatten() {
                let (Some(id), Some(extension)) =
                    (track["id"].as_str(), track["extension"].as_str())
                else {
                    continue;
                };
                let file = format!("{dir}{stem_name}/{id}.{extension}");
                let sound = decode_bytes(&self.read(&file)?)
                    .map_err(|e| Error::Tool(format!("{file}: {e}")))?;
                if stem_name == "vocals"
                    && LEAD.contains(&track["trackType"].as_str().unwrap_or_default())
                {
                    lead = add(&lead, &sound);
                }
                let sum = match stems.remove(stem_name) {
                    Some(so_far) => add(&so_far, &sound),
                    None => sound,
                };
                stems.insert(stem_name.to_string(), sum);
            }
        }
        let silence: Stereo = [Vec::new(), Vec::new()];
        let mix = stems.values().fold(silence.clone(), |mix, s| add(&mix, s));
        let len = mix[0].len();
        let full = |sound: &Stereo| -> Stereo {
            std::array::from_fn(|c| {
                let mut ch = sound[c].clone();
                ch.resize(len, 0.0);
                ch
            })
        };
        let stem = |key: &str| full(stems.get(key).unwrap_or(&silence));
        let (vocals, lead) = (stem("vocals"), full(&lead));
        let (drums, bass) = (stem("drums"), stem("bass"));
        let music = minus(&mix, &vocals);
        let other = minus(&minus(&music, &drums), &bass);
        let backing = minus(&vocals, &lead);
        Ok(Track::new(
            name,
            mix,
            [
                (Stem::Vocals, vocals),
                (Stem::Lead, lead),
                (Stem::Backing, backing),
                (Stem::Music, music),
                (Stem::Drums, drums),
                (Stem::Bass, bass),
                (Stem::Guitar, stem("guitar")),
                (Stem::Piano, stem("piano")),
                (Stem::Other, other),
            ],
        ))
    }
}

/// File names under `dir`, relative to `root`, `/`-separated.
fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
        match path.is_dir() {
            true => walk(root, &path, out),
            false => {
                if let Ok(relative) = path.strip_prefix(root) {
                    let parts: Vec<String> = relative
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect();
                    out.push(parts.join("/"));
                }
            }
        }
    }
}
