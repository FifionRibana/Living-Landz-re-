//! Minimal GeoJSON polyline reader (LL-B/LL-C).
//!
//! Hand-parses `MultiLineString` / `LineString` geometries from a GeoJSON string
//! into polylines, avoiding a `geojson` crate dependency. Lives in `shared` so
//! both the server (Ymir coastline) and the client (Ymir cliff debug overlay)
//! can reuse it. Coordinates are returned verbatim in the source's own space
//! (for Ymir: cell space, y=0 = south); the caller applies any transform/flip.

use serde::Deserialize;
use serde_json::Value;

/// Parse every `MultiLineString`/`LineString` geometry in a GeoJSON document
/// into polylines. Returns an empty vec on malformed input (callers treat empty as
/// "no data" rather than an error); see [`try_parse_multilinestring_geojson`].
pub fn parse_multilinestring_geojson(raw: &str) -> Vec<Vec<[f32; 2]>> {
    try_parse_multilinestring_geojson(raw).unwrap_or_default()
}

/// Same, keeping the reason when the document is malformed. Accepts a
/// `FeatureCollection`, a single `Feature`, or a bare geometry. Polylines with
/// fewer than 2 points are dropped.
pub fn try_parse_multilinestring_geojson(raw: &str) -> Result<Vec<Vec<[f32; 2]>>, String> {
    let json: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;

    let geometries: Vec<&Value> = if let Some(features) = json.get("features") {
        let features = features.as_array().ok_or("'features' is not a list")?;
        features.iter().filter_map(|f| f.get("geometry")).collect()
    } else {
        vec![json.get("geometry").unwrap_or(&json)]
    };

    let mut polylines = Vec::new();
    for geometry in geometries {
        let coordinates = geometry.get("coordinates").ok_or("geometry without coordinates")?;
        let lines: Vec<Vec<Vec<f64>>> = match geometry.get("type").and_then(Value::as_str) {
            Some("MultiLineString") => Vec::deserialize(coordinates),
            Some("LineString") => Vec::deserialize(coordinates).map(|line| vec![line]),
            other => return Err(format!("unsupported geometry {other:?}")),
        }
        .map_err(|e| e.to_string())?;
        for line in lines {
            if line.iter().any(|p| p.len() < 2) {
                return Err("point with fewer than 2 coordinates".to_string());
            }
            if line.len() >= 2 {
                polylines.push(line.iter().map(|p| [p[0] as f32, p[1] as f32]).collect());
            }
        }
    }
    Ok(polylines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_feature_collection_multilinestring() {
        let raw = r#"{
            "type": "FeatureCollection",
            "features": [
                {"geometry": {"type": "MultiLineString",
                    "coordinates": [[[0.0, 1.0], [2.0, 3.0]], [[4.0, 5.0], [6.0, 7.0], [8.0, 9.0]]]}}
            ]
        }"#;
        let pls = parse_multilinestring_geojson(raw);
        assert_eq!(pls.len(), 2);
        assert_eq!(pls[0], vec![[0.0, 1.0], [2.0, 3.0]]);
        assert_eq!(pls[1].len(), 3);
        assert_eq!(pls[1][2], [8.0, 9.0]);
    }

    #[test]
    fn drops_degenerate_and_handles_garbage() {
        // A 1-point line is dropped; malformed input yields empty.
        let one_pt = r#"{"geometry":{"type":"LineString","coordinates":[[0.0,0.0]]}}"#;
        assert!(parse_multilinestring_geojson(one_pt).is_empty());
        assert!(parse_multilinestring_geojson("not json").is_empty());
    }
}
