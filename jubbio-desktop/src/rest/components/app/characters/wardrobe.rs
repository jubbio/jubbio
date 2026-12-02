use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One of: "palette-midnight", "palette-lilac", "palette-mint", "face-sleepy", "face-grin", "face-surprised", "pilot-cap", "beanie", "cap", "headphones", "sunglasses", "shirt-tie", "tshirt", "hoodie", "puffer", "jeans", "shorts", "sneakers", "neckphones", "bowtie", "backpack".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AccessoryIdKind {
    #[serde(rename = "palette-midnight")]
    PaletteMidnight,
    #[serde(rename = "palette-lilac")]
    PaletteLilac,
    #[serde(rename = "palette-mint")]
    PaletteMint,
    #[serde(rename = "face-sleepy")]
    FaceSleepy,
    #[serde(rename = "face-grin")]
    FaceGrin,
    #[serde(rename = "face-surprised")]
    FaceSurprised,
    #[serde(rename = "pilot-cap")]
    PilotCap,
    #[serde(rename = "beanie")]
    Beanie,
    #[serde(rename = "cap")]
    Cap,
    #[serde(rename = "headphones")]
    Headphones,
    #[serde(rename = "sunglasses")]
    Sunglasses,
    #[serde(rename = "shirt-tie")]
    ShirtTie,
    #[serde(rename = "tshirt")]
    Tshirt,
    #[serde(rename = "hoodie")]
    Hoodie,
    #[serde(rename = "puffer")]
    Puffer,
    #[serde(rename = "jeans")]
    Jeans,
    #[serde(rename = "shorts")]
    Shorts,
    #[serde(rename = "sneakers")]
    Sneakers,
    #[serde(rename = "neckphones")]
    Neckphones,
    #[serde(rename = "bowtie")]
    Bowtie,
    #[serde(rename = "backpack")]
    Backpack,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

pub type AccessoryId = AccessoryIdKind;

pub type Outfit = std::collections::HashMap<String, AccessoryId>;

pub type Wardrobe = std::collections::HashMap<String, Outfit>;
