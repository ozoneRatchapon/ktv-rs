use std::collections::HashMap;

use serde::Deserialize;

use super::{Key, Theme};

pub const MIN_BPM: f64 = 40.0;
pub const MAX_BPM: f64 = 240.0;

/// What a chord sheet says about its song: enough to tell which songs join well.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SheetFacts {
    pub key: Option<Key>,
    pub bpm: Option<f64>,
    pub theme: Option<Theme>,
}

/// Keys and tempos by keypad code: the sheets the owner approved (`chords.json`, worker/chords.js) under the ones
/// written on this device (`ktv.sheets.v1`, public/chords.js).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetBook(HashMap<String, SheetFacts>);

#[derive(Deserialize)]
struct StoredSheet {
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    bpm: Option<f64>,
    /// Left out by a sheet written before themes: the published one counts. `null`: none.
    #[serde(default, deserialize_with = "present")]
    theme: Option<serde_json::Value>,
}

/// `Some(null)` for a field that is there but null (serde would say `None`).
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<serde_json::Value>, D::Error> {
    serde_json::Value::deserialize(d).map(Some)
}

impl SheetBook {
    /// Read both layers; an unreadable one counts as empty, and an unreadable song is left out.
    pub fn read(published: Option<&str>, drafts: Option<&str>) -> Self {
        let mut book: HashMap<String, SheetFacts> = HashMap::new();
        for json in [published, drafts].into_iter().flatten() {
            let songs: HashMap<String, serde_json::Value> = serde_json::from_str(json).unwrap_or_default();
            for (code, value) in songs {
                let Ok(sheet) = serde_json::from_value::<StoredSheet>(value) else { continue };
                let facts = SheetFacts {
                    key: sheet.key.and_then(|k| k.parse().ok()),
                    bpm: sheet.bpm.filter(|bpm| (MIN_BPM..=MAX_BPM).contains(bpm)),
                    theme: match sheet.theme {
                        Some(theme) => serde_json::from_value(theme).ok(),
                        None => book.get(&code).and_then(|facts| facts.theme),
                    },
                };
                book.insert(code, facts);
            }
        }
        Self(book)
    }

    pub fn get(&self, code: &str) -> SheetFacts {
        self.0.get(code).copied().unwrap_or_default()
    }

    /// Every song with a sheet: its code and facts, in no order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, SheetFacts)> {
        self.0.iter().map(|(code, facts)| (code.as_str(), *facts))
    }

    /// The song has a sheet, published or on this device.
    pub fn has(&self, code: &str) -> bool {
        self.0.contains_key(code)
    }
}
