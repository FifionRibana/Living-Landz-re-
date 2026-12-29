//! `--check-map` on a 64 × 64 extract of `seed23_8192` (a river entering a lake,
//! another leaving it for the sea), then on damaged copies that must be refused.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use server::world::check_map::{Report, check_map};
use server::world::resources::YmirMap;

const LAYER_WIDTH: usize = 64;

/// A copy of the extract that one test can damage.
struct Copy(PathBuf);

impl Copy {
    fn new(test: &str) -> Self {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extract_64.ymir");
        let dir = std::env::temp_dir().join(format!("living-landz-{}-{test}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for entry in fs::read_dir(source).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), dir.join(entry.file_name())).unwrap();
        }
        Self(dir)
    }

    fn edit_bytes(&self, file: &str, edit: impl Fn(&mut Vec<u8>)) {
        let mut bytes = fs::read(self.0.join(file)).unwrap();
        edit(&mut bytes);
        fs::write(self.0.join(file), bytes).unwrap();
    }

    fn edit_json(&self, file: &str, edit: impl Fn(&mut Value)) {
        let mut json = serde_json::from_slice(&fs::read(self.0.join(file)).unwrap()).unwrap();
        edit(&mut json);
        fs::write(self.0.join(file), json.to_string()).unwrap();
    }

    /// Drop the announced hashes, so that a test sees the check it is about.
    fn forget_hashes(&self) {
        self.edit_json("manifest.json", |m| m["provenance"]["files"] = Value::Array(vec![]));
    }

    fn check(&self) -> Report {
        check_map(&self.0, &self.0.join("check")).unwrap()
    }

    fn load_error(&self) -> String {
        YmirMap::load_dir(&self.0).err().expect("the damaged map was accepted").to_string()
    }

    #[track_caller]
    fn expect_error(&self, text: &str) {
        self.forget_hashes();
        let errors = self.check().errors;
        assert!(errors.iter().any(|e| e.contains(text)), "no '{text}' in {errors:?}");
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn layer<'a>(manifest: &'a mut Value, id: &str) -> &'a mut Value {
    manifest["layers"].as_array_mut().unwrap().iter_mut().find(|l| l["id"] == id).unwrap()
}

#[test]
fn intact_extract_passes() {
    let map = Copy::new("intact");
    let report = map.check();
    assert_eq!(report.errors, Vec::<String>::new());
    let written = fs::read_to_string(map.0.join("check/rapport.md")).unwrap();
    assert!(written.contains("`segments.discharge_m3s`"), "{written}");
    assert!(map.0.join("check/4-cote-et-rivieres.png").exists());
}

#[test]
fn images_are_north_up() {
    let map = Copy::new("north-up");
    // Turn the northernmost row (the last one in the file) into desert.
    map.edit_bytes("biome.u8", |b| {
        let start = b.len() - LAYER_WIDTH;
        b[start..].fill(7);
    });
    map.check();
    let image = image::open(map.0.join("check/2-biomes.png")).unwrap().to_rgb8();
    assert_eq!(image.get_pixel(0, 0).0, [225, 200, 140]);
    assert_ne!(image.get_pixel(0, 63).0, [225, 200, 140]);
}

#[test]
fn absent_layer_is_accepted() {
    let map = Copy::new("absent");
    map.edit_json("manifest.json", |m| layer(m, "biome")["present"] = false.into());
    assert!(YmirMap::load_dir(&map.0).unwrap().biome.is_empty());
}

#[test]
fn announced_layer_must_be_readable() {
    let map = Copy::new("missing-file");
    fs::remove_file(map.0.join("temperature.i16")).unwrap();
    assert!(map.load_error().contains("temperature.i16"));

    let map = Copy::new("truncated");
    map.edit_bytes("biome.u8", |b| b.truncate(100));
    assert!(map.load_error().contains("biome.u8: 100 bytes, expected 4096"));
    map.expect_error("lecture refusée");

    let map = Copy::new("wrong-type");
    map.edit_json("manifest.json", |m| layer(m, "lake_mask")["dtype"] = "u16".into());
    assert!(map.load_error().contains("lake_mask.u32: dtype"));
}

#[test]
fn malformed_text_layers_are_refused() {
    for file in ["rivers.json", "coastline.geojson", "lakes.json"] {
        let map = Copy::new(file);
        map.edit_bytes(file, |b| b.truncate(b.len() / 2));
        assert!(map.load_error().contains(file));
    }
}

#[test]
fn changed_content_is_noticed() {
    let map = Copy::new("hash");
    map.edit_bytes("precipitation.u16", |b| b[0] ^= 1);
    assert!(map.check().errors[0].contains("precipitation.u16"));
}

#[test]
fn layers_must_agree() {
    let map = Copy::new("biome-id");
    map.edit_bytes("biome.u8", |b| b[0] = 42);
    map.expect_error("biomes inconnus de Ymir : [42]");

    let map = Copy::new("lake-id");
    map.edit_json("lakes.json", |lakes| lakes[0]["base"]["id"] = 99.into());
    map.expect_error("absents de `lakes.json` : {10}");
    map.expect_error("absents de `lake_mask` : {99}");

    let map = Copy::new("water-class");
    map.edit_bytes("water_class.u8", |b| b.fill(1));
    map.expect_error("océan à 0 m ou au-dessus");

    let map = Copy::new("coast");
    map.edit_json("coastline.geojson", |g| {
        let lines = &mut g["features"][0]["geometry"]["coordinates"];
        for p in lines.as_array_mut().unwrap().iter_mut().flat_map(|l| l.as_array_mut().unwrap()) {
            p[1] = (63.0 - p[1].as_f64().unwrap()).into();
        }
    });
    map.expect_error("la côte passe à 0 m");
}

#[test]
fn rivers_must_flow_to_water() {
    let map = Copy::new("river-outside");
    map.edit_json("rivers.json", |r| r["segments"][0]["points"][0][0] = 900.into());
    map.expect_error("hors de la grille : 1");

    let map = Copy::new("river-link");
    map.edit_json("rivers.json", |r| r["segments"][0]["downstream"] = 77.into());
    map.expect_error("tronçon inexistant : 1");

    let map = Copy::new("river-loop");
    map.edit_json("rivers.json", |r| r["segments"][0]["downstream"] = 0.into());
    map.expect_error("dans une boucle : 1");

    let map = Copy::new("river-reversed");
    map.edit_json("rivers.json", |r| {
        for segment in r["segments"].as_array_mut().unwrap() {
            segment["points"].as_array_mut().unwrap().reverse();
        }
    });
    map.expect_error("rivière remonte");
    map.expect_error("finissent sur la terre");
}
