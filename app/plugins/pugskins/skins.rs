//! What League says about champions and skins, cut down to what the page needs.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Champion to skin. A champion's default skin is its number times 1000.
pub type Choices = BTreeMap<i64, i64>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chroma {
    pub id: i64,
    pub name: String,
    pub colors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skin {
    pub id: i64,
    pub name: String,
    pub tile: String,
    /// Only owned ones.
    pub chromas: Vec<Chroma>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Champion {
    pub id: i64,
    pub name: String,
    /// The default skin first, then the owned ones.
    pub skins: Vec<Skin>,
}

impl Champion {
    pub fn has(&self, skin: i64) -> bool {
        self.skins.iter().any(|s| s.id == skin || s.chromas.iter().any(|c| c.id == skin))
    }
}

/// Only really owned ones, as League's rentals end.
fn owned(v: &Value) -> bool {
    v["ownership"]["owned"] == true
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().into()
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn skin(s: &Value) -> Option<Skin> {
    let chroma = |c: &Value| {
        Some(Chroma { id: c["id"].as_i64()?, name: text(&c["name"]), colors: list(&c["colors"]).iter().map(text).collect() })
    };
    Some(Skin {
        id: s["id"].as_i64()?,
        name: text(&s["name"]),
        tile: text(&s["tilePath"]),
        chromas: list(&s["chromas"]).iter().filter(|c| owned(c)).filter_map(chroma).collect(),
    })
}

/// From League's list of champions. Other modes have copies of champions with
/// numbers from 10000 on, and "None" is -1: neither can be chosen for.
pub fn champions(v: &Value) -> Vec<Champion> {
    let mut all: Vec<Champion> = list(v)
        .iter()
        .filter_map(|c| {
            let id = c["id"].as_i64().filter(|id| (1..10_000).contains(id))?;
            let base = id * 1000;
            let mut skins: Vec<Skin> =
                list(&c["skins"]).iter().filter(|s| s["id"] == base || owned(s)).filter_map(skin).collect();
            skins.sort_by_key(|s| s.id);
            // Without its default skin something is wrong with the answer.
            (skins.first()?.id == base).then(|| Champion { id, name: text(&c["name"]), skins })
        })
        .collect();
    all.sort_by_key(|c| c.name.to_lowercase());
    all
}

/// Whether League knows yet what the account owns. Just after logging in it can
/// list everything as not owned.
pub fn ready(v: &Value) -> bool {
    list(v).iter().any(|c| c["id"].as_i64().is_some_and(|id| id > 0) && owned(c))
}

/// The skins League has saved. None if they aren't where they should be.
pub fn saved(v: &Value) -> Option<Choices> {
    v["data"]["skins"].as_object()?.iter().map(|(c, s)| Some((c.parse().ok()?, s.as_i64()?))).collect()
}
