use super::WEAR;

/// The quality as it is felt: whole down to half of the condition, then lower and lower.
pub fn value(quality: f64, condition: f64) -> f64 {
    let rule = &WEAR.effect;
    if condition >= rule.worn_below {
        return quality;
    }
    quality * (rule.worn_floor + (1.0 - rule.worn_floor) * condition / rule.worn_below)
}

/// What a tool, a weapon or a garment multiplies, by its felt quality: 1 for an ordinary one.
pub fn effect(value: f64) -> f64 {
    let rule = &WEAR.effect;
    if value < rule.norm {
        1.0 - (1.0 - rule.at_0) * (1.0 - value / rule.norm)
    } else {
        1.0 + (rule.at_100 - 1.0) * (value - rule.norm) / (100.0 - rule.norm)
    }
}

/// The condition left after some use, counted in the unit of its class: hours of work for a tool.
/// What has no class does not wear, and an unknown material wears as iron does.
pub fn wear(class: &str, condition: f64, quality: f64, amount: f64, material: &str) -> f64 {
    let points = WEAR.wear.get(class).map_or(0.0, |rule| rule.points);
    let span = &WEAR.wear_quality;
    let by_quality = span.at_0 + (span.at_100 - span.at_0) * quality / 100.0;
    let by_material = WEAR.material_wear.get(material).copied().unwrap_or(1.0);
    (condition - points * amount * by_quality * by_material).max(0.0)
}
