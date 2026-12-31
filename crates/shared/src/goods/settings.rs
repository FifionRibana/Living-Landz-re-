use std::sync::LazyLock;

use serde::Deserialize;

const FILE: &str = include_str!("../../../../assets/data/usure.json");

/// Every setting of quality and wear, from `assets/data/usure.json`. No other number may lie
/// about elsewhere.
pub static WEAR: LazyLock<Settings> = LazyLock::new(|| serde_json::from_str(FILE).unwrap());

#[derive(Debug, Deserialize)]
pub struct Settings {
    pub stack: Stack,
}

/// How far apart two piles may be and still be put together.
#[derive(Debug, Deserialize)]
pub struct Stack {
    pub quality_gap: f64,
    pub freshness_gap: f64,
}
