use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ItemId(pub String);

/// The engine reads only `id`. `data` is kept as the input gave it, so
/// `--json` output round-trips.
#[derive(Clone, Debug)]
pub struct Item {
    pub id: ItemId,
    pub data: serde_json::Value,
}
