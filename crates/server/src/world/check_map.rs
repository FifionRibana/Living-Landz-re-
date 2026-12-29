//! `--check-map`: read a `.ymir` map, write a report and a few images, then stop.
//! Needs neither the database nor `game-seed`.
//!
//! Images are north up, east right. Ymir stores row 0 = south, so image row 0 is
//! the last map row.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use image::{Rgb, RgbImage};
use rayon::prelude::*;
use serde::Serialize;
use serde_json::Value;

use super::components::whittaker_to_biome;
use super::resources::{RawLake, YmirManifest, YmirMap};
use shared::rivers::{RiverNetwork, RiverSegment};

type Failure = Box<dyn std::error::Error>;

const MAX_IMAGE_SIZE: u32 = 2048;

/// `ymir.WhittakerBiome@v1`: name and colour of each id, as Ymir defines them
/// (`climate/biomes.rs` in the Ymir repository). Id 0 is reserved.
const YMIR_BIOMES: [(&str, [u8; 3]); 13] = [
    ("(réservé)", [255, 0, 255]),
    ("océan", [30, 50, 90]),
    ("toundra", [200, 205, 215]),
    ("forêt boréale", [70, 110, 90]),
    ("prairie tempérée", [200, 195, 110]),
    ("forêt tempérée", [80, 160, 80]),
    ("forêt humide tempérée", [40, 110, 70]),
    ("désert", [225, 200, 140]),
    ("savane", [190, 175, 90]),
    ("forêt tropicale saisonnière", [120, 175, 70]),
    ("forêt tropicale humide", [20, 110, 50]),
    ("lac", [60, 110, 175]),
    ("zone humide", [95, 140, 120]),
];

/// The report being written, in French Markdown.
#[derive(Default)]
pub struct Report {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    body: String,
}

impl Report {
    fn title(&mut self, text: &str) {
        let _ = writeln!(self.body, "\n## {text}\n");
    }

    fn line(&mut self, text: impl AsRef<str>) {
        let _ = writeln!(self.body, "{}", text.as_ref());
    }

    /// Record a check: a line when it passes, an error when it does not.
    fn check(&mut self, ok: bool, text: String) {
        self.line(format!("- {} {text}", if ok { "✓" } else { "✗" }));
        if !ok {
            self.errors.push(text);
        }
    }

    fn warn(&mut self, text: String) {
        self.line(format!("- ⚠ {text}"));
        self.warnings.push(text);
    }

    fn to_markdown(&self, map: &str) -> String {
        let mut out = format!(
            "# Contrôle de la carte {map}\n\n{} erreur(s), {} avertissement(s).\n",
            self.errors.len(),
            self.warnings.len()
        );
        for error in &self.errors {
            let _ = writeln!(out, "- ✗ {error}");
        }
        for warning in &self.warnings {
            let _ = writeln!(out, "- ⚠ {warning}");
        }
        out + &self.body
    }
}

/// Check the map directory `dir`; write `rapport.md` and the images into `out`.
pub fn check_map(dir: &Path, out: &Path) -> Result<Report, Failure> {
    std::fs::create_dir_all(out)?;
    let mut report = Report::default();

    match inventory(dir, &mut report) {
        Err(e) => report.errors.push(format!("manifest.json : {e}")),
        Ok(()) => match YmirMap::load_dir(dir) {
            Err(e) => report.errors.push(format!("lecture refusée : {e}")),
            Ok(map) => {
                check_layers(&map, &mut report);
                check_lakes(&map, &mut report);
                check_biomes(&map, &mut report);
                check_rivers(&map, &mut report);
                write_images(&map, out)?;
            }
        },
    }

    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    std::fs::write(out.join("rapport.md"), report.to_markdown(&name))?;
    Ok(report)
}

// ── 1. Inventory ──────────────────────────────────────────────────────────

fn inventory(dir: &Path, report: &mut Report) -> Result<(), Failure> {
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json"))?)?;
    let manifest: YmirManifest = serde_json::from_value(raw.clone())?;
    let c = &manifest.continent;

    report.title("Carte");
    report.line(format!(
        "- {} × {} points, {:.2} m par point, {:.0} km de côté\n- altitudes annoncées : {} à {} m",
        c.grid.width,
        c.grid.height,
        c.km_per_cell * 1000.0,
        c.km_per_cell * c.grid.width as f32,
        c.max_depth_m,
        c.max_elevation_m,
    ));
    if let Some(l) = manifest.layers.iter().find(|l| l.id == "height") {
        if let (Some(lo), Some(hi)) = (l.min_m, l.max_m) {
            let real = (c.sea_level_m - lo) / (hi - lo);
            let announced = c.vertical_scale.sea_level_norm;
            if (real - announced).abs() > 0.001 {
                report.warn(format!(
                    "`sea_level_norm` vaut {announced}, mais 0 m est à {real:.4} dans \
                     `height` : prise comme seuil, la valeur annoncée met la mer à {:.0} m",
                    lo + announced * (hi - lo)
                ));
            }
        }
    }

    report.title("Inventaire");
    report.line("| couche | annoncée | fichier | octets attendus | octets lus | minimum | maximum | empreinte |");
    report.line("|---|---|---|---|---|---|---|---|");
    let rows: Vec<(String, Option<String>)> = manifest
        .layers
        .par_iter()
        .map(|layer| {
            let file = layer.file.clone().unwrap_or_default();
            if !layer.present {
                return (format!("| {} | non | {file} | | | | | |", layer.id), None);
            }
            let bytes = match std::fs::read(dir.join(&file)) {
                Ok(bytes) => bytes,
                Err(e) => {
                    let row = format!("| {} | oui | {file} | | illisible | | | |", layer.id);
                    return (row, Some(format!("{file} : {e}")));
                }
            };
            let dtype = layer.dtype.as_deref().unwrap_or("");
            let is_raw = !file.ends_with(".png");
            let cell = match dtype {
                "u8" => 1,
                "u16" | "i16" => 2,
                "u32" | "f32" => 4,
                _ => 0,
            };
            let expected = layer.width.unwrap_or(0) as usize * layer.height.unwrap_or(0) as usize * cell;
            let (expected, (lo, hi)) = if is_raw && expected > 0 {
                (Some(expected), min_max(&bytes, dtype))
            } else {
                (None, Default::default())
            };
            let hash = announced_hash(&raw, &file);
            let hash_ok = hash.as_ref().map(|h| *h == fnv1a64(&bytes));
            let row = format!(
                "| {} | oui | {file} | {} | {} | {lo} | {hi} | {} |",
                layer.id,
                expected.map(|e| e.to_string()).unwrap_or_default(),
                bytes.len(),
                match hash_ok {
                    Some(true) => "identique",
                    Some(false) => "différente",
                    None => "non annoncée",
                }
            );
            let error = if expected.is_some_and(|e| e != bytes.len()) {
                Some(format!("{file} : {} octets, {} attendus", bytes.len(), expected.unwrap()))
            } else if hash_ok == Some(false) {
                Some(format!("{file} : contenu différent de celui que Ymir a exporté"))
            } else {
                None
            };
            (row, error)
        })
        .collect();
    for (row, error) in rows {
        report.line(row);
        report.errors.extend(error);
    }

    let absent: Vec<&str> =
        manifest.layers.iter().filter(|l| !l.present).map(|l| l.id.as_str()).collect();
    report.line(format!("\nCouches absentes : {}.", list(&absent)));
    let declared: BTreeSet<&str> =
        manifest.layers.iter().filter_map(|l| l.file.as_deref()).chain(["manifest.json"]).collect();
    let mut extra: Vec<String> = std::fs::read_dir(dir)?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| !declared.contains(name.as_str()))
        .collect();
    extra.sort();
    report.line(format!("\nFichiers présents sans être annoncés comme couches : {}.", list(&extra)));

    report.title("Champs que le lecteur ignore");
    report.line(format!("- manifest.json : {}", list(&ignored_fields(&raw, &manifest))));
    // A malformed file is reported by the strict loader, not here.
    let read = |file: &str| -> Option<Value> {
        serde_json::from_str(&std::fs::read_to_string(dir.join(file)).ok()?).ok()
    };
    if let Some(rivers) = read("rivers.json") {
        if let Ok(parsed) = serde_json::from_value::<RiverNetwork>(rivers.clone()) {
            report.line(format!("- rivers.json : {}", list(&ignored_fields(&rivers, &parsed))));
        }
    }
    if let Some(lakes) = read("lakes.json") {
        if let Ok(parsed) = serde_json::from_value::<Vec<RawLake>>(lakes.clone()) {
            report.line(format!("- lakes.json : {}", list(&ignored_fields(&lakes, &parsed))));
        }
    }
    Ok(())
}

fn list(names: &[impl AsRef<str>]) -> String {
    if names.is_empty() {
        return "aucun".to_string();
    }
    names.iter().map(|n| format!("`{}`", n.as_ref())).collect::<Vec<_>>().join(", ")
}

fn min_max(bytes: &[u8], dtype: &str) -> (String, String) {
    fn scan<const N: usize>(bytes: &[u8], decode: fn([u8; N]) -> f64) -> (String, String) {
        let (lo, hi) = bytes
            .chunks_exact(N)
            .map(|c| decode(c.try_into().unwrap()))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
        (lo.to_string(), hi.to_string())
    }
    match dtype {
        "u8" => scan::<1>(bytes, |b| b[0] as f64),
        "u16" => scan::<2>(bytes, |b| u16::from_le_bytes(b) as f64),
        "i16" => scan::<2>(bytes, |b| i16::from_le_bytes(b) as f64),
        "u32" => scan::<4>(bytes, |b| u32::from_le_bytes(b) as f64),
        "f32" => scan::<4>(bytes, |b| f32::from_le_bytes(b) as f64),
        _ => Default::default(),
    }
}

/// The hash Ymir wrote for `file` in `provenance.files`.
fn announced_hash(manifest: &Value, file: &str) -> Option<String> {
    let files = manifest["provenance"]["files"].as_array()?;
    let entry = files.iter().find(|f| f["file"] == file)?;
    Some(entry["fnv1a64"].as_str()?.to_string())
}

fn fnv1a64(bytes: &[u8]) -> String {
    let hash = bytes
        .iter()
        .fold(0xcbf29ce484222325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{hash:016x}")
}

/// Keys of `raw` that are lost once read into `parsed`.
fn ignored_fields(raw: &Value, parsed: &impl Serialize) -> Vec<String> {
    fn walk(raw: &Value, read: &Value, path: &str, out: &mut BTreeSet<String>) {
        match (raw, read) {
            (Value::Object(raw), Value::Object(read)) => {
                for (key, value) in raw {
                    let path = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
                    match read.get(key) {
                        Some(read) => walk(value, read, &path, out),
                        None => {
                            out.insert(path);
                        }
                    }
                }
            }
            (Value::Array(raw), Value::Array(read)) => {
                raw.iter().zip(read).for_each(|(raw, read)| walk(raw, read, path, out));
            }
            _ => {}
        }
    }
    let mut out = BTreeSet::new();
    walk(raw, &serde_json::to_value(parsed).unwrap_or_default(), "", &mut out);
    out.into_iter().collect()
}

// ── 3. Cross checks ───────────────────────────────────────────────────────

fn check_layers(map: &YmirMap, report: &mut Report) {
    let hf = &map.height;
    let (w, h) = (hf.width, hf.height);
    let step = hf.metres_per_height_unit();

    report.title("Croisements");

    let outside = map.coastline.iter().flatten().filter(|p| !in_grid(map, **p)).count();
    report.check(outside == 0, format!("points de côte hors de la grille : {outside}"));
    let mut offsets: Vec<f32> =
        map.coastline.iter().flatten().map(|p| metres_between_points(map, *p).abs()).collect();
    offsets.sort_by(f32::total_cmp);
    if let Some(worst) = offsets.last() {
        // The height is stored in steps, so the coast cannot be closer than that.
        let median = offsets[offsets.len() / 2];
        report.check(
            *worst <= 4.0 * step,
            format!(
                "la côte passe à 0 m : écart médian {median:.2} m, maximum {worst:.2} m, sur {} \
                 points et {} lignes (pas de l'altitude : {step:.2} m)",
                offsets.len(),
                map.coastline.len()
            ),
        );
    }

    if !map.water_class.is_empty() {
        let mut count = [0usize; 4];
        let (mut high_sea, mut low_land) = (0, 0);
        for (&class, &v) in map.water_class.iter().zip(&hf.data) {
            count[class.min(3) as usize] += 1;
            let metres = hf.metres_of_u16(v);
            high_sea += (class == 1 && metres >= 0.0) as usize;
            low_land += (class == 0 && metres < 0.0) as usize;
        }
        report.check(count[3] == 0, format!("classes d'eau inconnues : {} points", count[3]));
        report.check(
            high_sea == 0,
            format!("océan à 0 m ou au-dessus : {high_sea} points sur {}", count[1]),
        );
        report.line(format!(
            "- terre : {} points, dont {low_land} sous 0 m ; eau intérieure sous 0 m : {} points",
            count[0], count[2]
        ));
    }

    // Row 0 must be the south: near sea level, the equator side is the warmer one.
    if !map.temperature.is_empty() {
        let mean = |rows: std::ops::Range<u32>| {
            let cells = (rows.start * w) as usize..(rows.end * w) as usize;
            let low: Vec<f64> = cells
                .filter(|&i| hf.metres_of_u16(hf.data[i]) < 50.0)
                .map(|i| map.temperature[i] as f64 / 100.0)
                .collect();
            low.iter().sum::<f64>() / low.len() as f64
        };
        let (first, last) = (mean(0..h / 4), mean(h - h / 4..h));
        report.line(format!(
            "- température sous 50 m : {first:.1} °C sur le premier quart des lignes, {last:.1} °C \
             sur le dernier ; dans l'hémisphère nord, le premier quart est donc au {}",
            if first >= last { "sud" } else { "nord" }
        ));
    }
}

fn check_lakes(map: &YmirMap, report: &mut Report) {
    if map.lake_mask.is_empty() {
        return;
    }
    report.title("Lacs");
    let w = map.height.width as usize;
    // id → (cell count, sum of x, sum of y)
    let mut cells = std::collections::BTreeMap::<u32, (usize, usize, usize)>::new();
    for (i, &id) in map.lake_mask.iter().enumerate().filter(|(_, id)| **id != 0) {
        let lake = cells.entry(id).or_default();
        *lake = (lake.0 + 1, lake.1 + i % w, lake.2 + i / w);
    }
    let known: BTreeSet<u32> = map.lakes.iter().map(|l| l.id).collect();
    let drawn: BTreeSet<u32> = cells.keys().copied().collect();
    report.check(
        drawn.is_subset(&known),
        format!("numéros de `lake_mask` absents de `lakes.json` : {:?}", &drawn - &known),
    );
    report.check(
        known.is_subset(&drawn),
        format!("lacs de `lakes.json` absents de `lake_mask` : {:?}", &known - &drawn),
    );
    report.line("\n| lac | surface | niveau | profondeur | depuis l'ouest | depuis le nord |");
    report.line("|---|---|---|---|---|---|");
    for lake in &map.lakes {
        let Some((n, x, y)) = cells.get(&lake.id) else { continue };
        report.line(format!(
            "| {} | {:.1} km² | {:.0} m | {:.0} m | {:.0} % | {:.0} % |",
            lake.id,
            lake.area_km2,
            lake.level_m,
            lake.depth_m,
            100.0 * *x as f32 / (n * w) as f32,
            100.0 - 100.0 * *y as f32 / (n * map.height.height as usize) as f32,
        ));
    }
}

fn check_biomes(map: &YmirMap, report: &mut Report) {
    if map.biome.is_empty() {
        return;
    }
    report.title("Biomes");
    let mut count = [0usize; 256];
    map.biome.iter().for_each(|&id| count[id as usize] += 1);
    let present = (0..256).filter(|&id| count[id] > 0);
    let unknown: Vec<usize> =
        present.clone().filter(|&id| id == 0 || id >= YMIR_BIOMES.len()).collect();
    report.check(unknown.is_empty(), format!("numéros de biomes inconnus de Ymir : {unknown:?}"));
    report.line("\n| numéro | biome dans Ymir | part de la carte | biome dans le jeu |");
    report.line("|---|---|---|---|");
    for id in present {
        report.line(format!(
            "| {id} | {} | {:.2} % | {:?} |",
            YMIR_BIOMES.get(id).map_or("?", |b| b.0),
            100.0 * count[id] as f32 / map.biome.len() as f32,
            whittaker_to_biome(id as u8),
        ));
    }
}

// ── 4. Rivers ─────────────────────────────────────────────────────────────

fn check_rivers(map: &YmirMap, report: &mut Report) {
    let segments = &map.rivers.segments;
    if segments.is_empty() {
        return;
    }
    report.title("Rivières");
    let points = || segments.iter().flat_map(|s| &s.points);
    report.line(format!("- {} tronçons, {} points", segments.len(), points().count()));

    let outside = points().filter(|p| !in_grid(map, **p)).count();
    report.check(outside == 0, format!("points de rivière hors de la grille : {outside}"));
    let empty = segments.iter().filter(|s| s.points.is_empty()).count();
    report.check(empty == 0, format!("tronçons sans point : {empty}"));

    let next = |s: &RiverSegment| s.downstream.map(|d| d as usize);
    let dangling = segments.iter().filter(|s| next(s).is_some_and(|d| d >= segments.len())).count();
    report.check(dangling == 0, format!("liens aval vers un tronçon inexistant : {dangling}"));
    let looping = (0..segments.len())
        .filter(|&start| {
            // More hops than segments means the walk came back on itself.
            let mut at = Some(start);
            for _ in 0..=segments.len() {
                at = at.and_then(|i| segments.get(i)).and_then(next);
            }
            at.is_some()
        })
        .count();
    report.check(looping == 0, format!("tronçons pris dans une boucle : {looping}"));
    if report.errors.iter().any(|e| e.contains("rivière") || e.contains("tronçon")) {
        report.line("- altitude et arrivée non contrôlées, à cause des erreurs ci-dessus");
        return;
    }

    let height = |p: &[f32; 2]| map.height.metres_at(p[0] as u32, p[1] as u32);
    let step = map.height.metres_per_height_unit();
    let mut climbs = 0;
    let mut gaps = 0;
    for segment in segments {
        let after = next(segment).map(|d| &segments[d].points[0]);
        let mut lowest = f32::INFINITY;
        for p in segment.points.iter().chain(after) {
            climbs += (height(p) > lowest + step) as usize;
            lowest = lowest.min(height(p));
        }
        let end = segment.points[segment.points.len() - 1];
        gaps += after
            .is_some_and(|p| (p[0] - end[0]).abs() > 1.0 || (p[1] - end[1]).abs() > 1.0)
            as usize;
    }
    report.check(climbs == 0, format!("points où une rivière remonte : {climbs}"));
    report.check(gaps == 0, format!("coupures entre un tronçon et le suivant : {gaps}"));

    if map.water_class.is_empty() {
        return;
    }
    // A mouth is in the water, or its last point touches it.
    let (mut sea, mut lake, mut lake_shore, mut land) = (0, 0, 0, Vec::new());
    for (i, segment) in segments.iter().enumerate().filter(|(_, s)| s.downstream.is_none()) {
        let end = segment.points[segment.points.len() - 1];
        let (x, y) = (end[0] as u32, end[1] as u32);
        let is_lake = |x, y| {
            map.lake_id_at(x, y).unwrap_or(0) != 0 || map.water_class_at(x, y) == Some(2)
        };
        let around = |test: &dyn Fn(u32, u32) -> bool| {
            (y.saturating_sub(1)..=(y + 1).min(map.height.height - 1)).any(|y| {
                (x.saturating_sub(1)..=(x + 1).min(map.height.width - 1)).any(|x| test(x, y))
            })
        };
        if is_lake(x, y) {
            lake += 1;
        } else if around(&|x, y| map.water_class_at(x, y) == Some(1)) {
            sea += 1;
        } else if around(&is_lake) {
            lake_shore += 1;
        } else {
            land.push(i);
        }
    }
    report.check(land.is_empty(), format!("rivières qui finissent sur la terre : {land:?}"));
    report.line(format!(
        "- arrivées : {sea} en mer, {lake} dans un lac, {lake_shore} au bord d'un lac (dernier \
         point à une case de l'eau)"
    ));
}

fn in_grid(map: &YmirMap, p: [f32; 2]) -> bool {
    (0.0..=(map.height.width - 1) as f32).contains(&p[0])
        && (0.0..=(map.height.height - 1) as f32).contains(&p[1])
}

/// Bilinear height at a fractional position, where whole numbers are map points.
fn metres_between_points(map: &YmirMap, p: [f32; 2]) -> f32 {
    let hf = &map.height;
    let (x, y) = (p[0].max(0.0), p[1].max(0.0));
    let (fx, fy) = (x.fract(), y.fract());
    let at = |dx: u32, dy: u32| {
        hf.metres_at((x as u32 + dx).min(hf.width - 1), (y as u32 + dy).min(hf.height - 1))
    };
    let bottom = at(0, 0) * (1.0 - fx) + at(1, 0) * fx;
    let top = at(0, 1) * (1.0 - fx) + at(1, 1) * fx;
    bottom * (1.0 - fy) + top * fy
}

// ── 5. Images ─────────────────────────────────────────────────────────────

fn write_images(map: &YmirMap, out: &Path) -> Result<(), Failure> {
    let relief = render(map, |x, y| relief_color(map, x, y));
    relief.save(out.join("1-altitude.png"))?;
    if !map.biome.is_empty() {
        let index = |x, y| map.biome[(y * map.height.width + x) as usize] as usize;
        render(map, |x, y| YMIR_BIOMES.get(index(x, y)).unwrap_or(&YMIR_BIOMES[0]).1)
            .save(out.join("2-biomes.png"))?;
    }
    if !map.water_class.is_empty() {
        render(map, |x, y| water_color(map, x, y)).save(out.join("3-eau.png"))?;
    }

    let mut lines = relief;
    for line in &map.coastline {
        draw_line(&mut lines, map, line, 0, Rgb([20, 20, 20]));
    }
    for river in &map.rivers.segments {
        let radius = river.strahler_order.saturating_sub(1).min(3) as i64;
        draw_line(&mut lines, map, &river.points, radius, Rgb([0, 70, 255]));
    }
    lines.save(out.join("4-cote-et-rivieres.png"))?;
    Ok(())
}

/// Map points per image pixel.
fn reduction(map: &YmirMap) -> u32 {
    map.height.width.max(map.height.height).div_ceil(MAX_IMAGE_SIZE)
}

/// Draw the map north up, averaging the colours of the points under each pixel.
fn render(map: &YmirMap, color: impl Fn(u32, u32) -> [u8; 3] + Sync) -> RgbImage {
    let k = reduction(map);
    let (w, h) = (map.height.width / k, map.height.height / k);
    let mut image = RgbImage::new(w, h);
    image.par_enumerate_pixels_mut().for_each(|(px, py, pixel)| {
        let mut sum = [0u32; 3];
        for y in 0..k {
            for x in 0..k {
                let c = color(px * k + x, (h - 1 - py) * k + y);
                (0..3).for_each(|i| sum[i] += c[i] as u32);
            }
        }
        *pixel = Rgb(sum.map(|s| (s / (k * k)) as u8));
    });
    image
}

/// Altitude colour, lit from the north-west.
fn relief_color(map: &YmirMap, x: u32, y: u32) -> [u8; 3] {
    const LAND: [(f32, [f32; 3]); 6] = [
        (0.0, [110.0, 160.0, 100.0]),
        (200.0, [165.0, 190.0, 115.0]),
        (600.0, [215.0, 200.0, 140.0]),
        (1500.0, [175.0, 130.0, 90.0]),
        (2800.0, [150.0, 140.0, 135.0]),
        (4000.0, [250.0, 250.0, 250.0]),
    ];
    let hf = &map.height;
    let metres = hf.metres_at(x, y);
    if metres < 0.0 {
        let deep = (-metres / 3000.0).min(1.0).sqrt();
        return [120.0 - 100.0 * deep, 175.0 - 125.0 * deep, 205.0 - 105.0 * deep].map(|c| c as u8);
    }
    let above = LAND.iter().position(|(m, _)| *m > metres).unwrap_or(LAND.len() - 1).max(1);
    let ((m0, c0), (m1, c1)) = (LAND[above - 1], LAND[above]);
    let t = ((metres - m0) / (m1 - m0)).min(1.0);

    let east = hf.metres_at((x + 1).min(hf.width - 1), y) - hf.metres_at(x.saturating_sub(1), y);
    let north = hf.metres_at(x, (y + 1).min(hf.height - 1)) - hf.metres_at(x, y.saturating_sub(1));
    // Relief exaggerated 3 times: a pixel covers a wide area.
    let slope = 3.0 / (2.0 * hf.metres_per_cell());
    let normal = bevy::math::Vec3::new(-east * slope, -north * slope, 1.0).normalize();
    let light = normal.dot(bevy::math::Vec3::new(-1.0, 1.0, 1.4).normalize()).max(0.0) / 0.7;
    [0, 1, 2].map(|i| ((c0[i] + (c1[i] - c0[i]) * t) * light.min(1.25)).clamp(0.0, 255.0) as u8)
}

/// Sea in blue, lakes in cyan, inland water below 0 m outside any lake in red.
fn water_color(map: &YmirMap, x: u32, y: u32) -> [u8; 3] {
    let lake = map.lake_id_at(x, y).unwrap_or(0) != 0;
    match map.water_class_at(x, y) {
        _ if lake => [0, 190, 230],
        Some(0) => [225, 220, 205],
        Some(1) => [35, 65, 120],
        Some(2) => [230, 40, 40],
        _ => [255, 0, 255],
    }
}

fn draw_line(image: &mut RgbImage, map: &YmirMap, line: &[[f32; 2]], radius: i64, color: Rgb<u8>) {
    let k = reduction(map) as f32;
    let (w, h) = (image.width() as i64, image.height() as i64);
    // Whole numbers are map points, whose centre is half a point further.
    let to_pixel = |p: &[f32; 2]| ((p[0] + 0.5) / k, h as f32 - (p[1] + 0.5) / k);
    for pair in line.windows(2) {
        let ((x0, y0), (x1, y1)) = (to_pixel(&pair[0]), to_pixel(&pair[1]));
        let steps = (x1 - x0).abs().max((y1 - y0).abs()).ceil().clamp(1.0, 4096.0);
        for i in 0..=steps as u32 {
            let t = i as f32 / steps;
            let (cx, cy) = ((x0 + (x1 - x0) * t) as i64, (y0 + (y1 - y0) * t) as i64);
            for y in cy - radius..=cy + radius {
                for x in cx - radius..=cx + radius {
                    if (0..w).contains(&x) && (0..h).contains(&y) {
                        image.put_pixel(x as u32, y as u32, color);
                    }
                }
            }
        }
    }
}
