//! The interface without a server, on sample data that lives only here.
//!
//! `cargo vitrine` opens it, the left and right arrows change screen.
//! `cargo vitrine -- --images` saves every screen to `target/vitrine`, then quits.
//! `cargo vitrine -- --images 21 22` saves those whose name starts so.

use std::sync::Arc;

use bevy::prelude::*;
use bevy::render::view::window::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::window::WindowResolution;

use shared::grid::GridCell;
use shared::atlas::BuildingAtlas;
use shared::kit::BUILDINGS;
use shared::wildlife::{Flock, FlockView};
use shared::{BuildingCategoryEnum, BuildingTypeEnum, OrganizationType, ProfessionEnum};

use super::fabric::FabricPlugin;
use super::sample;
use super::screens::clock::{Now, Season};
use super::screens::facts::{Person, Task};
use super::screens::orders::Order;
use super::screens::pages::Subject;
use super::screens::beasts::Sign;
use super::screens::lords::Visitor;
use super::screens::field::{Fence, FieldSheet};
use super::screens::flock::FlockSheet;
use super::screens::sheet::{CellSheet, Offer, Page, Room};
use super::screens::*;
use super::systems::panels::auth::{login, register};
use super::systems::panels::character_creation::{character, resources::CharacterCreationState};
use super::systems::panels::coat_of_arms_creation::{
    coat_of_arms, resources::CoatOfArmsCreationState,
};
use super::systems::panels::pause_menu::pause;
use super::text::{self, Key};
use super::theme::{self, Theme};
use super::widgets::*;
use crate::grid::resources::Verdict;
use crate::states::{GameView, Overlay};

type Draw = fn(&mut ChildSpawnerCommands, &mut Kit);

/// File name, close to the capture's, fabric tint, content.
const SCREENS: [(&str, f32, Draw); 73] = [
    ("00_connexion", 0.0, login),
    ("00_compte", 0.0, register),
    ("00_personnage", 0.0, |p, kit| {
        character(p, kit, &CharacterCreationState::default())
    }),
    ("00_blason", 0.0, |p, kit| {
        coat_of_arms(p, kit, &CoatOfArmsCreationState::default())
    }),
    ("00_pause", 0.3, pause),
    ("01_carte", 0.3, map_screen),
    ("01_carte_alerte", 0.3, alert_screen),
    ("02_bandeau_reduit", 0.3, reduced_screen),
    ("04_fiche_case", 0.3, cell_screen),
    ("04_fiche_champ", 0.3, field_screen),
    ("04_fiche_bergerie", 0.3, fold_screen),
    ("05_fiche_atelier", 0.3, workshop_screen),
    ("05_fiche_moulin", 0.3, mill_screen),
    ("05_avant_un_ordre", 0.3, before_work_screen),
    ("05_ordre_fatigue", 0.3, |p, kit| {
        question_screen(p, kit, false)
    }),
    ("05_ordre_refuse", 0.3, |p, kit| {
        question_screen(p, kit, true)
    }),
    ("06_choisir_batiment", 0.3, choice_screen),
    ("07_fiche_personne", 0.3, person_screen),
    ("08_combat_offre", 0.3, |p, kit| fight_screen(p, kit, 0)),
    ("08_combat_choisir", 0.3, |p, kit| fight_screen(p, kit, 1)),
    ("08_combat_reagir", 0.3, |p, kit| fight_screen(p, kit, 2)),
    ("08_combat_en_cours", 0.3, |p, kit| fight_screen(p, kit, 3)),
    ("08_combat_fini", 0.3, |p, kit| fight_screen(p, kit, 4)),
    ("09_duel_defi", 0.3, |p, kit| duel_screen(p, kit, 0)),
    ("09_duel_choisir", 0.3, |p, kit| duel_screen(p, kit, 1)),
    ("09_duel_reagir", 0.3, |p, kit| duel_screen(p, kit, 2)),
    ("09_duel_attendre", 0.3, |p, kit| duel_screen(p, kit, 3)),
    ("09_duel_fini", 0.3, |p, kit| duel_screen(p, kit, 4)),
    ("19_bataille_appel", 0.3, |p, kit| battle_screen(p, kit, 0)),
    ("19_bataille_choisir", 0.3, |p, kit| battle_screen(p, kit, 1)),
    ("19_bataille_en_cours", 0.3, |p, kit| battle_screen(p, kit, 2)),
    ("19_bataille_reagir", 0.3, |p, kit| battle_screen(p, kit, 3)),
    ("19_bataille_finie", 0.3, |p, kit| battle_screen(p, kit, 4)),
    ("20_gens_groupes", 0.3, |p, kit| people(p, kit, people::TROOPS, 0)),
    ("10_a_faire", 0.3, |p, kit| side(p, kit, Overlay::Todo)),
    ("12_rues", 0.3, |p, kit| works(p, kit, 0, false)),
    ("13_maisons", 0.3, |p, kit| works(p, kit, 1, false)),
    ("13_champs_choix", 0.3, |p, kit| works(p, kit, works::FIELDS, false)),
    ("12_agrandir", 0.3, |p, kit| extend_screen(p, kit, false)),
    ("12_equipe", 0.3, |p, kit| extend_screen(p, kit, true)),
    ("13_champs_peints", 0.3, |p, kit| works(p, kit, works::FIELDS, true)),
    ("14_temps", 0.3, |p, kit| side(p, kit, Overlay::Time)),
    ("20_gens_liste", 0.3, |p, kit| people(p, kit, 1, 0)),
    ("21_gens_detail", 0.3, |p, kit| people(p, kit, 0, 0)),
    ("22_gens_etat", 0.3, |p, kit| people(p, kit, 0, 1)),
    ("23_gens_equipement", 0.3, |p, kit| people(p, kit, 0, 2)),
    ("24_gens_familles", 0.3, |p, kit| people(p, kit, 3, 0)),
    ("25_gens_besoins", 0.3, |p, kit| people(p, kit, 2, 0)),
    ("26_gens_former", 0.3, |p, kit| people(p, kit, 4, 0)),
    ("30_domaine_resume", 0.3, |p, kit| domain(p, kit, 0)),
    ("31_domaine_batiments", 0.3, |p, kit| domain(p, kit, 1)),
    ("31_domaine_terres", 0.3, |p, kit| domain(p, kit, domain::LANDS)),
    ("32_domaine_finances", 0.3, |p, kit| domain(p, kit, 3)),
    ("33_domaine_charges", 0.3, |p, kit| domain(p, kit, 4)),
    ("34_domaine_embleme", 0.3, |p, kit| domain(p, kit, 5)),
    ("35_domaine_pouvoir", 0.3, |p, kit| domain(p, kit, 6)),
    ("40_production_ordres", 0.3, |p, kit| {
        production(p, kit, 0, false)
    }),
    ("41_production_reserves", 0.3, |p, kit| {
        production(p, kit, 1, false)
    }),
    ("42_production_liste", 0.3, |p, kit| {
        production(p, kit, 1, true)
    }),
    ("50_marche_marchandises", 0.3, |p, kit| market(p, kit, 0)),
    ("51_marche_recrues", 0.3, |p, kit| market(p, kit, 1)),
    ("60_encyclopedie", 0.3, |p, kit| {
        book_screen(p, kit, Subject::Job(ProfessionEnum::Blacksmith))
    }),
    ("60_competence", 0.3, |p, kit| {
        book_screen(p, kit, Subject::Skill(101))
    }),
    ("60_objet", 0.3, |p, kit| {
        book_screen(p, kit, Subject::Item(21))
    }),
    ("60_matiere", 0.3, |p, kit| {
        book_screen(p, kit, Subject::Item(1))
    }),
    ("60_batiment", 0.3, |p, kit| {
        book_screen(p, kit, Subject::Building(BuildingTypeEnum::Forge))
    }),
    ("60_besoin", 0.3, |p, kit| {
        book_screen(p, kit, Subject::Need(shared::people::Need::Care))
    }),
    ("60_monde", 0.3, |p, kit| {
        book_screen(p, kit, Subject::Topic(pages::Topic::Stress))
    }),
    ("70_messages", 0.3, messages_screen),
    ("71_evenements", 0.3, events_screen),
    ("80_region", 0.3, region_screen),
    ("90_reglages", 0.3, settings_screen),
    ("95_composants", 0.0, parts_screen),
];

#[derive(Resource, Default)]
struct Current(usize);

#[derive(Component)]
struct Root;

pub fn run() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Living Landz : vitrine".into(),
                    resolution: WindowResolution::new(1280, 720).with_scale_factor_override(1.0),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                file_path: "../../assets".into(),
                ..default()
            }),
    )
    .add_plugins((
        bevy_ui_text_input::TextInputPlugin,
        FabricPlugin,
        WidgetsPlugin,
    ))
    .insert_resource(ClearColor(Color::srgb_u8(0xdc, 0xe4, 0xe0)))
    .init_resource::<Current>()
    .add_systems(Startup, |mut commands: Commands| {
        commands.spawn(Camera2d);
    })
    .add_systems(
        Update,
        (dye, draw).chain().run_if(resource_changed::<Current>),
    );
    if std::env::args().any(|arg| arg == "--images") {
        app.add_systems(Update, save_images);
    } else {
        app.add_systems(Update, change_screen);
    }
    app.run();
}

fn change_screen(keys: Res<ButtonInput<KeyCode>>, mut current: ResMut<Current>) {
    if keys.just_pressed(KeyCode::ArrowRight) {
        current.0 = (current.0 + 1) % SCREENS.len();
    } else if keys.just_pressed(KeyCode::ArrowLeft) {
        current.0 = (current.0 + SCREENS.len() - 1) % SCREENS.len();
    }
}

/// Leave each screen the time to load, save it, then go to the next one.
fn save_images(
    mut commands: Commands,
    time: Res<Time>,
    mut current: ResMut<Current>,
    mut wait: Local<Option<Timer>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some((name, ..)) = SCREENS.get(current.0) else {
        exit.write(AppExit::Success);
        return;
    };
    let mut asked = std::env::args().skip(2).peekable();
    if asked.peek().is_some() && !asked.any(|start| name.starts_with(&start)) {
        current.0 += 1;
        *wait = None;
        return;
    }
    let wait = wait.get_or_insert_with(|| Timer::from_seconds(4.0, TimerMode::Once));
    if current.is_changed() {
        wait.reset();
    }
    if !wait.tick(time.delta()).just_finished() {
        return;
    }
    std::fs::create_dir_all("target/vitrine").expect("cannot create target/vitrine");
    let path = format!("target/vitrine/{name}.png");
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path))
        .observe(|_: On<ScreenshotCaptured>, mut current: ResMut<Current>| current.0 += 1);
}

fn dye(mut theme: ResMut<Theme>, current: Res<Current>) {
    if let Some((_, tint, _)) = SCREENS.get(current.0) {
        theme.fabric = theme::fabric_color(theme::EMBLEM[0], theme::EMBLEM[1], *tint);
    }
}

fn draw(
    mut commands: Commands,
    mut kit: Kit,
    current: Res<Current>,
    old: Query<Entity, With<Root>>,
) {
    let Some((.., content)) = SCREENS.get(current.0) else {
        return;
    };
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let node = Node {
        width: percent(100),
        height: percent(100),
        ..default()
    };
    commands
        .spawn((Root, node))
        .with_children(|p| content(p, &mut kit));
}

fn spot(left: f32, top: f32, width: f32) -> Node {
    let node = Node {
        width: px(width),
        ..default()
    };
    at(left, top, node)
}

fn portrait(theme: &Theme, name: &str) -> Option<Handle<Image>> {
    Some(theme.image(&format!("sprites/portraits/{name}_colonist.jpg")))
}

const FACES: [&str; 6] = [
    "male/02m",
    "female/17f",
    "male/05m",
    "female/30f",
    "male/08m",
    "male/11m",
];

fn face(theme: &Theme, i: usize) -> Token {
    Token {
        image: portrait(theme, FACES[i % FACES.len()]),
        ..default()
    }
}

/// The people of Ribanes: name, job, place, task and its end, percent done.
const PEOPLE: [(&str, ProfessionEnum, &str, &str, &str, u32); 9] = [
    (
        "Jean-Michel",
        ProfessionEnum::Blacksmith,
        "Forge",
        "Clous",
        "demain",
        40,
    ),
    (
        "Ysolde",
        ProfessionEnum::Hunter,
        "Forêt tempérée",
        "Chasse",
        "16 h",
        70,
    ),
    (
        "Björn",
        ProfessionEnum::Blacksmith,
        "Forge",
        "Haches × 6",
        "16 h",
        70,
    ),
    (
        "Aude",
        ProfessionEnum::Merchant,
        "Place du marché",
        "Tient le marché",
        "20 h",
        55,
    ),
    ("Colin", ProfessionEnum::Settler, "Lieu de culte", "", "", 0),
    (
        "Berthe",
        ProfessionEnum::Cook,
        "Cuisine",
        "Pain × 120",
        "18 h",
        85,
    ),
    (
        "Thibault",
        ProfessionEnum::Carpenter,
        "Charpenterie",
        "Planches × 80",
        "demain",
        55,
    ),
    (
        "Sibylle",
        ProfessionEnum::Healer,
        "Lieu de culte",
        "Soins",
        "18 h",
        60,
    ),
    (
        "Eudes",
        ProfessionEnum::Brewer,
        "Brasserie",
        "Bière × 40",
        "22 h",
        20,
    ),
];

fn cell_at(i: usize) -> GridCell {
    GridCell { q: i as i32, r: 0 }
}

fn everyone(theme: &Theme) -> Vec<Person> {
    let game = sample::game();
    PEOPLE
        .iter()
        .enumerate()
        .map(|(i, (name, job, place, ..))| Person {
            id: i as u64,
            name: (*name).into(),
            first_name: (*name).into(),
            job: *job,
            face: face(theme, i).image.unwrap_or_default(),
            task: tasks(theme).into_iter().find(|t| t.people[0].0 == i as u64),
            cell: cell_at(i),
            place: (*place).into(),
            state: Some(Arc::new(sample::state(&game, i, *job))),
            coins: 24,
            lord: i == 0,
            mine: true,
        })
        .collect()
}

fn tasks(theme: &Theme) -> Vec<Task> {
    PEOPLE
        .iter()
        .enumerate()
        .filter(|(_, person)| !person.3.is_empty())
        .map(|(i, (_, _, place, name, end, done))| Task {
            token: None,
            work: Some(i as u64),
            site: None,
            name: (*name).into(),
            icon: "production",
            done: *done,
            end: (*end).into(),
            cell: cell_at(i),
            place: (*place).into(),
            people: vec![(i as u64, face(theme, i).image.unwrap_or_default())],
            field: None,
        })
        .collect()
}

const NOW: Now = Now {
    month: 12,
    day: 26,
    hour: 14,
    season: Season::Winter,
    moon: 4,
};

fn header(kit: &Kit, view: GameView, side: Overlay) -> header::Header {
    header::Header {
        name: "Bourg de Ribanes".into(),
        emblem: None,
        screen: (side != Overlay::Events).then_some(view),
        side,
        reduced: false,
        values: false,
        food: "9 j".into(),
        coins: "1 240".into(),
        temperature: "−3°".into(),
        now: NOW,
        moon: Some(kit.theme.image("sprites/moons/full_moon.png")),
        letters: 3,
        events: 5,
    }
}

fn building(theme: &Theme, kind: BuildingTypeEnum) -> Option<Handle<Image>> {
    let mut atlas = BuildingAtlas::default();
    atlas.load();
    let name = atlas.get_variations(kind)?.first()?;
    Some(theme.image(&format!("sprites/buildings/{name}.png")))
}

fn row_of_people(theme: &Theme, chosen: Option<u64>) -> map::People {
    let mut faces: Vec<_> = everyone(theme)
        .into_iter()
        .map(|person| map::Face {
            id: person.id,
            name: person.first_name,
            image: person.face,
            end: person.task.map(|task| task.end),
            chosen: chosen == Some(person.id),
            player: person.lord,
            mine: true,
        })
        .collect();
    let around = faces.split_off(1);
    map::People {
        building: building(theme, BuildingTypeEnum::Forge),
        here: faces,
        around,
        by_free: false,
        values: false,
    }
}

/// The map's frame, with a panel open or not.
fn map_with(p: &mut ChildSpawnerCommands, kit: &mut Kit, side: Overlay, chosen: Option<u64>) {
    let theme = kit.theme.clone();
    header(kit, GameView::Map, side).draw(p, kit);
    let buttons = map::MapButtons {
        alone: matches!(side, Overlay::Works | Overlay::Todo),
        todo: 6,
        moving: false,
        alert: None,
    };
    buttons.draw(p, kit);
    row_of_people(&theme, chosen).draw(p, kit);
}

fn map_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    map_with(p, kit, Overlay::None, None);
}

fn alert_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    header(kit, GameView::Map, Overlay::None).draw(p, kit);
    let alert = sample::alerts().into_iter().next();
    map::MapButtons { alone: false, todo: 8, moving: false, alert }.draw(p, kit);
    row_of_people(&kit.theme.clone(), None).draw(p, kit);
}

fn reduced_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    let mut header = header(kit, GameView::Map, Overlay::None);
    header.reduced = true;
    header.draw(p, kit);
    row_of_people(&kit.theme.clone(), None).draw(p, kit);
}

fn cell_sheet(theme: &Theme) -> CellSheet {
    CellSheet {
        cell: cell_at(0),
        // Without a map there is no cell to stand beside.
        inside: false,
        page: Page::Overview,
        title: "Forêt tempérée".into(),
        about: Subject::Land(shared::BiomeTypeEnum::TropicalDeciduousForest),
        trees: Some("Chêne, hêtre et charme".into()),
        icon: None,
        picture: theme.image("ui/backgrounds/terrain_TropicalDeciduousForest.jpg"),
        thumbnail: false,
        shore: Key::Inland,
        levels: None,
        poor: None,
        lines: vec![],
        works: vec![],
        gathers: vec![(
            shared::ResourceSpecificTypeEnum::Wood,
            "Bois".into(),
            "30 s".into(),
            3,
        )],
        someone_here: true,
        could_come: 0,
        can_build: true,
        can_found: false,
        built: false,
        size: None,
        grows: None,
        site: None,
        offers: vec![],
        plan: None,
        field: None,
        flock: None,
        beasts: vec![],
        lords: vec![],
        tends: None,
        alone: false,
        market: Some(6),
    }
}

fn cell_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    map_with(p, kit, Overlay::None, None);
    let sign = |icon, name: &str, words: &str| Sign { icon, name: name.into(), words: words.into() };
    CellSheet {
        beasts: vec![
            sign("renard", "Cerf × 9", "Mange, vers le nord-est"),
            sign("patte", "Traces : Loup", "environ 5, vers le sud, il y a 2 h"),
        ],
        lords: vec![Visitor {
            player: 2,
            name: "Thierry de Valmont".into(),
            face: everyone(&kit.theme.clone())[3].face.clone(),
            near: true,
            in_reach: true,
        }],
        ..cell_sheet(&kit.theme.clone())
    }
    .draw(p, kit);
}

fn field_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    map_with(p, kit, Overlay::None, None);
    let field = FieldSheet {
        stage: Key::StageGreen.into(),
        grown: Some(42),
        left: Some("23 j".into()),
        soil: 61,
        harvest: Some((Key::Kilos.with(214), vec!["Mangé par les bêtes : −18\u{a0}%".into(), "Sol à 61 : −8\u{a0}%".into()])),
        months: None,
        rotation: Some(vec!["Trèfle".into()]),
        fence: Fence::Possible { cost: Some(sample::cost("Bois", 30, 24)), why: Key::DeerEat.with(4) },
        now: "Blé".into(),
        choices: vec![],
    };
    CellSheet { title: "Champ : blé".into(), trees: None, gathers: vec![], can_build: false, field: Some(field), ..cell_sheet(&kit.theme.clone()) }
        .draw(p, kit);
}

fn fold_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    map_with(p, kit, Overlay::None, None);
    let view = FlockView {
        cell: cell_at(0),
        kind: Flock::Sheep,
        count: 37,
        fenced: false,
        shepherd: true,
        indoors: false,
        alone: false,
        raid: None,
    };
    CellSheet {
        title: "Bergerie".into(),
        about: Subject::Building(BuildingTypeEnum::Bergerie),
        trees: None,
        gathers: vec![],
        can_build: false,
        built: true,
        flock: Some(FlockSheet { view, fence: Some(sample::cost("Bois", 20, 24)) }),
        ..cell_sheet(&kit.theme.clone())
    }
    .draw(p, kit);
}

fn workshop_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    let theme = kit.theme.clone();
    map_with(p, kit, Overlay::None, None);
    let mut under_way = tasks(&theme).into_iter();
    CellSheet {
        title: "Forge".into(),
        icon: building(&theme, BuildingTypeEnum::Forge),
        picture: theme.image("ui/backgrounds/building_forge.jpg"),
        levels: Some([3.5, 1.0]),
        poor: Some((18, "Il pleut dedans")),
        lines: vec![under_way.next(), under_way.next()],
        gathers: vec![],
        can_build: false,
        built: true,
        size: Some([2, 3]),
        grows: Some((BuildingTypeEnum::Forge, 3)),
        ..cell_sheet(&theme)
    }
    .draw(p, kit);
}

fn before_work_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    let theme = kit.theme.clone();
    map_with(p, kit, Overlay::None, None);
    let (page, offer, plan) = sample::plan(&everyone(&theme));
    CellSheet {
        title: "Forge".into(),
        icon: building(&theme, BuildingTypeEnum::Forge),
        picture: theme.image("ui/backgrounds/building_forge.jpg"),
        page,
        offers: vec![offer],
        plan: Some(plan),
        built: true,
        ..cell_sheet(&theme)
    }
    .draw(p, kit);
}

/// The menu, as the seed of the server fills it.
fn offers(theme: &Theme, categories: &[BuildingCategoryEnum]) -> Vec<Offer> {
    let game = sample::game();
    let kinds = game.buildable(categories);
    kinds
        .map(|kind| Offer {
            order: Order::Build(kind),
            name: Subject::Building(kind).name(&game),
            image: building(theme, kind),
            time: (game.building_type(kind))
                .map(|kind| clock::duration(kind.construction_duration_seconds)),
            about: Subject::Building(kind),
            costs: (game.building_costs(kind.to_id().into()).iter())
                .map(|cost| sample::cost(&game.item_name(cost.item_id, 1), cost.quantity, 24))
                .collect(),
            room: BUILDINGS.contains_key(&kind).then_some(match kind.to_id() % 7 {
                0 => Room::Size(0),
                1 => Room::None(shared::land::NoRoom::Streets),
                2..4 => Room::Size(2),
                _ => Room::Size(3),
            }),
            refused: (kind == BuildingTypeEnum::Charbonniere).then(|| shared::territory::Refusal::NoStreet.phrase("")),
            // As in a hamlet.
            locked: Some(shared::territory::rank_for(kind)).filter(|rank| *rank > shared::territory::Rank::Hamlet),
        })
        .collect()
}

/// A building without a picture of its own: the thumbnail from the kit.
fn mill_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    let theme = kit.theme.clone();
    map_with(p, kit, Overlay::None, None);
    let image = building(&theme, BuildingTypeEnum::Moulin);
    CellSheet {
        title: "Moulin".into(),
        about: Subject::Building(BuildingTypeEnum::Moulin),
        icon: image.clone(),
        picture: image.unwrap_or_default(),
        thumbnail: true,
        built: true,
        ..cell_sheet(&theme)
    }
    .draw(p, kit);
}

fn choice_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    let theme = kit.theme.clone();
    map_with(p, kit, Overlay::None, None);
    CellSheet {
        page: Page::Buildings(0),
        offers: offers(&theme, &[]),
        ..cell_sheet(&theme)
    }
    .draw(p, kit);
}

fn person_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    let theme = kit.theme.clone();
    map_with(p, kit, Overlay::None, Some(1));
    let person = everyone(&theme).swap_remove(1);
    let wheel = sample::wheel(&sample::game(), std::slice::from_ref(&person), 0);
    person::PersonSheet {
        person,
        pieces: wheel.map_or(vec![], |wheel| wheel.pieces),
        best: vec![
            ("Chasse".into(), 11),
            ("Exploration".into(), 3),
            ("Tir".into(), 3),
        ],
        others: 0,
        moving: false,
        can_found: false,
    }
    .draw(p, kit);
}

/// Two people against two wolves, as the engine plays it.
fn fight_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit, stage: usize) {
    use shared::combat::{Action::*, COMBAT, Fight, Fighter, Person, Posture, Reaction::*};
    use shared::people::Stats;
    use shared::protocol::combat::{FightMsg, FighterView, Stage};
    let theme = kit.theme.clone();
    map_with(p, kit, Overlay::None, None);
    let ours: Vec<_> = everyone(&theme).into_iter().skip(1).take(2).collect();
    let person = Person {
        side: 0,
        stats: Stats { vigor: 12, dexterity: 12, perception: 11, mind: 11, will: 12, presence: 11 },
        level: 4.0,
        ranged_level: 0.0,
        weapon: COMBAT.weapon("ironSword").unwrap(),
        quality: 60.0,
        armor: COMBAT.armor("none").unwrap(),
        shield: false,
        posture: Posture::Defensive,
        habit: None,
    };
    let wolf = || Fighter::foe(COMBAT.foe("wolf").unwrap(), 1, 50.0);
    let mut fight = Fight::new(vec![Fighter::person(&person), Fighter::person(&person), wolf(), wolf()], 3, 1);
    if stage > 0 {
        fight.run_on();
        while fight.log.len() < 9 {
            match fight.step() {
                shared::combat::Step::Act { by, .. } => {
                    let order = fight.habit(by);
                    fight.order(order);
                }
                shared::combat::Step::React { on, choices, .. } => {
                    let usual = fight.fighters[on].usual(&choices);
                    fight.react(usual);
                }
                shared::combat::Step::TurnOver => {}
                shared::combat::Step::Over => break,
            }
        }
    }
    let stage = match stage {
        0 => Stage::Offer { fights: true, seconds: 14.0 },
        1 => Stage::Choose {
            seconds: 11.0,
            who: vec![(0, vec![Strike, Heavy, Feint, Guard, Flee], false), (1, vec![Strike, Heavy, Feint, Guard, Flee], true)],
        },
        2 => Stage::React {
            seconds: 5.0,
            by: 2,
            on: 0,
            action: Strike,
            choices: vec![(Dodge, 0.58), (Parry, 0.47), (Brace, 1.0), (Counter, 0.34)],
            usual: Some(Dodge),
        },
        3 => Stage::Continuous,
        _ => Stage::Over {
            won: true,
            report: vec![
                format!("{} et {} ont vaincu deux loups.", ours[0].first_name, ours[1].first_name),
                format!("{} : blessure légère, 3 jours.", ours[1].first_name),
                "Butin : 2 × Fourrure.".into(),
            ],
        },
    };
    let fighters = fight.fighters.iter().enumerate().map(|(i, one)| FighterView {
        unit_id: ours.get(i).map(|person| person.id),
        name: ours.get(i).map(|person| person.first_name.clone()).unwrap_or_default(),
        foe: one.foe.clone(),
        life: one.life.max(0),
        max_life: one.max_life,
        breath: (one.breath * 5 / one.max_breath) as u8,
        stands: one.stands(),
        habit: Some(one.habit).filter(|_| one.side == 0),
    });
    let msg = FightMsg {
        id: 1,
        cell: cell_at(0),
        fighters: fighters.collect(),
        turn: fight.turn,
        stage,
        dangerous: true,
        rank: 0,
        log: fight.log,
        duel: None,
    };
    let faces = ours.iter().map(|person| Some(person.face.clone())).chain([None, None]).collect();
    fight::FightPanel { fight: msg, faces, target: Some(2), until: 12.0, picture: None }.draw(p, kit);
}

fn duel_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit, stage: usize) {
    use shared::combat::{Action::*, COMBAT, Fight, Fighter, Order, Person, Posture, Reaction::*, Step};
    use shared::people::Stats;
    use shared::protocol::combat::{Duel, Duelist, Face, FightMsg, FighterView, Stage};
    let theme = kit.theme.clone();
    map_with(p, kit, Overlay::None, None);
    let someone = |vigor, dexterity, perception, weapon, shield| {
        Fighter::person(&Person {
            side: 0,
            stats: Stats { vigor, dexterity, perception, mind: 11, will: 12, presence: 11 },
            level: 6.0,
            ranged_level: 0.0,
            weapon: COMBAT.weapon(weapon).unwrap(),
            quality: 60.0,
            armor: COMBAT.armor("none").unwrap(),
            shield,
            posture: Posture::Defensive,
            habit: Some(Parry),
        })
    };
    let pair = [someone(15, 13, 14, "ironSword", true), someone(12, 16, 13, "ironSword", false)];
    let mut fight = Fight::duel(pair, 11);
    let turns = [0, 0, 2, 2, 60][stage];
    while fight.turn < turns || !matches!(fight.step(), Step::TurnOver | Step::Over) {
        match fight.step() {
            Step::React { .. } => fight.react(Some(Brace)),
            Step::Over => break,
            _ => fight.plan(&[0, 1].map(|i| Order { action: Strike, target: Some(1 - i) })),
        }
    }
    let odds = vec![(Dodge, 0.68), (Parry, 0.87), (Brace, 1.0), (Counter, 0.59)];
    let mine = vec![Strike, Heavy, Feint, Guard, Flee, Yield];
    let stage = match stage {
        0 => Stage::Challenge { by: 1, seconds: 52.0 },
        1 => Stage::Choose { seconds: 12.0, who: vec![(0, mine, false)] },
        2 => Stage::React { seconds: 5.0, by: 1, on: 0, action: Strike, choices: odds, usual: Some(Parry) },
        3 => Stage::Watch { seconds: 5.0, by: 0, on: 1, action: Heavy },
        _ => Stage::Over {
            won: fight.fighters[0].stands(),
            report: vec![
                "Thierry a gagné son duel contre Odon : Odon ne peut plus se battre.".into(),
                "Odon : blessure légère, 3 jours.".into(),
                "Thierry : blessure légère, 3 jours.".into(),
            ],
        },
    };
    let names = ["Odon", "Thierry"];
    let fighters = fight.fighters.iter().zip(names).enumerate().map(|(i, (one, name))| FighterView {
        unit_id: Some(i as u64),
        name: name.into(),
        foe: None,
        life: one.life,
        max_life: one.max_life,
        breath: (one.breath * 5 / one.max_breath) as u8,
        stands: one.stands(),
        habit: Some(one.habit).filter(|_| i == 0),
    });
    let lord = |domain: &str, arms: &str, one: &Fighter| Duelist {
        face: Face::default(),
        domain: Some(domain.into()),
        arms: arms.into(),
        vigor: one.stats.vigor,
        dexterity: one.stats.dexterity,
        perception: one.stats.perception,
    };
    let lords = vec![
        lord("Bourg de Ribanes", "épée et bouclier", &fight.fighters[0]),
        lord("Valmont", "épée", &fight.fighters[1]),
    ];
    let begun = !matches!(stage, Stage::Challenge { .. });
    let msg = FightMsg {
        id: 1,
        cell: cell_at(0),
        fighters: fighters.collect(),
        turn: fight.turn,
        stage,
        dangerous: false,
        rank: 0,
        duel: Some(Duel { mine: 0, lords, first: fight.quickest() }),
        log: fight.log,
    };
    let faces = everyone(&theme).into_iter().skip(2).take(2).map(|person| Some(person.face)).collect();
    let picture = begun.then(|| theme.image("ui/backgrounds/terrain_Grassland.jpg"));
    fight::FightPanel { fight: msg, faces, target: None, until: 12.0, picture }.draw(p, kit);
}

fn muster(everyone: &[Person]) -> troops::Muster {
    use shared::protocol::combat::Troop;
    let ids: Vec<u64> = everyone.iter().filter(|one| !one.lord).map(|one| one.id).collect();
    troops::Muster {
        troops: vec![
            Troop { id: 1, officer: Some(ids[0]), members: ids[..3].to_vec() },
            Troop { id: 2, officer: Some(ids[3]), members: ids[3..5].to_vec() },
        ],
        chosen: 0,
        arms: [(ids[0], "Épée en fer".to_string()), (ids[1], "Arc en bois".to_string())].into(),
    }
}

/// As on the first two captures: four groups of ours, two bands and one in the woods.
fn battle_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit, step: usize) {
    use shared::combat::{Battle, BattleStep, COMBAT, Fighter, Group, GroupKind, Officer, Posture, Reaction::*};
    use shared::protocol::combat::{BattleMsg, BattleStage, GroupView, OwnGroup};
    let theme = kit.theme.clone();
    map_with(p, kit, Overlay::None, None);
    let body = |side| Fighter::foe(COMBAT.foe("bandit").unwrap(), side, 50.0);
    let leads = Some(Officer { presence: 14.0, command: 8.0 });
    let group = |side, kind, count, q, r| Group::new(side, kind, body(side), count, GridCell { q, r }, leads);
    let groups = vec![
        group(0, GroupKind::Infantry, 24, 6, 0),
        group(0, GroupKind::Archers, 16, 4, 0),
        group(0, GroupKind::Spears, 20, 4, 2),
        group(0, GroupKind::Archers, 8, 7, -2),
        group(1, GroupKind::Infantry, 34, 10, 0),
        group(1, GroupKind::Archers, 14, 11, -1),
        group(1, GroupKind::Infantry, 24, 9, 1),
    ];
    let ground = [(GridCell { q: 9, r: 1 }, "forest".to_string()), (GridCell { q: 4, r: 0 }, "forge".to_string())];
    let mut battle = Battle::new(groups, ground.into(), 3);
    let postures = [Posture::Defensive, Posture::Cautious, Posture::Defensive, Posture::Cautious];
    let posture = |i: usize| postures.get(i).copied().unwrap_or(Posture::Aggressive);
    let turns = [0, 0, 3, 3, 8][step];
    loop {
        match battle.step() {
            BattleStep::Over => break,
            BattleStep::TurnOver if battle.turn >= turns => break,
            BattleStep::React { .. } => battle.react(battle.usual().unwrap_or(Brace)),
            BattleStep::TurnOver => battle.plan(&(0..7).map(|i| battle.habit(i, posture(i))).collect::<Vec<_>>()),
        }
    }
    let commands: Vec<_> = (0..7).map(|i| battle.habit(i, posture(i))).collect();
    let names = ["Odon", "Maël", "Renaud", "Ysolde", "la bande de pillards", "la bande d'archers", "la bande de rôdeurs"];
    let view = |(i, one): (usize, &Group)| {
        let hidden = one.side == 1 && battle.is_hidden(i);
        GroupView {
            side: one.side,
            name: if hidden { String::new() } else { names[i].into() },
            face: None,
            kind: Some(one.kind).filter(|_| !hidden),
            shields: i == 0,
            count: Some(one.count).filter(|_| !hidden),
            first: one.first,
            cells: one.cells.clone(),
            officer: one.officer.is_some(),
            lord: i == 0 && step == 2,
            routs: one.routs,
            active: one.is_active(),
            ours: (one.side == 0).then(|| OwnGroup {
                morale: one.morale as f32,
                allowed: battle.allowed(i),
                order: commands[i].0,
                target: commands[i].1,
                chosen: i == 0,
                risk: 0.24,
            }),
        }
    };
    let orders: Vec<_> = commands.iter().map(|one| one.0).collect();
    let msg = BattleMsg {
        id: 1,
        cell: GridCell { q: 6, r: 0 },
        mine: if step == 0 { 1 } else { 0 },
        sides: ["Ana".into(), if step == 0 { "Hugues".into() } else { "Les pillards".into() }],
        turn: battle.turn,
        stage: match step {
            0 => BattleStage::Challenge { seconds: 52.0 },
            3 => BattleStage::React {
                seconds: 5.0,
                by: 4,
                on: 0,
                order: shared::combat::GroupOrder::Charge,
                choices: vec![(Dodge, 0.42), (Parry, 0.61), (Brace, 1.0), (Counter, 0.35)],
                usual: Some(Brace),
            },
            4 => BattleStage::Over {
                won: true,
                report: vec![
                    "Ana : bataille gagnée contre les pillards.".into(),
                    "Ana : 2 morts (Jehan, Colin), 3 blessés (Maël, Bo, Guy), 1 dispersé (Remi).".into(),
                ],
            },
            _ => BattleStage::Choose { seconds: 38.0, ready: false },
        },
        groups: battle.groups.iter().enumerate().map(view).collect(),
        order: battle.likely_order(&orders).into_iter().map(|(i, quick)| (i, quick as f32)).collect(),
        log: battle.log.iter().filter(|event| event.turn == battle.turn).cloned().collect(),
        ground: battle.ground.iter().map(|(cell, slug)| (*cell, slug.clone())).collect(),
        lord_able: true,
    };
    let faces = everyone(&theme).into_iter().skip(1).take(4).map(|one| Some(one.face)).chain([None, None, None]);
    battle::BattlePanel { battle: msg, faces: faces.collect(), chosen: 0, until: 38.0, map: true }.draw(p, kit);
}

fn side(p: &mut ChildSpawnerCommands, kit: &mut Kit, side: Overlay) {
    let theme = kit.theme.clone();
    map_with(p, kit, side, None);
    if side == Overlay::Todo {
        todo::Todo {
            tab: 0,
            alerts: sample::alerts(),
            tasks: tasks(&theme),
            people: everyone(&theme),
        }
        .draw(p, kit);
    } else {
        time::TimePanel {
            now: NOW,
            next: (Season::Spring, 84),
            moon: None,
            wolves: true,
        }
        .draw(p, kit);
    }
}

fn works(p: &mut ChildSpawnerCommands, kit: &mut Kit, tab: usize, painted: bool) {
    let theme = kit.theme.clone();
    map_with(p, kit, Overlay::Works, None);
    works::Works {
        tab,
        street: Some((3, 160)),
        home: 0,
        homes: offers(&theme, sheet::HOMES),
        stopped: None,
        there: Some(2),
        useless: false,
        free: Some(Ok(())),
        sites: 1,
        fields: fields(painted),
        extend: default(),
    }
    .draw(p, kit);
}

/// Choosing who leaves, or the team on its way and the report of another one.
fn extend_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit, away: bool) {
    use shared::protocol::survey::Report;
    use shared::territory::{Stage, guess, needs, rations};
    let theme = kit.theme.clone();
    map_with(p, kit, Overlay::Works, None);
    let people = everyone(&theme).into_iter().skip(1).enumerate().map(|(i, person)| extend::Candidate {
        person,
        level: 9.0 - i as f32,
        rank: (i < 4).then_some(i),
    });
    works::Works {
        tab: works::EXTEND,
        street: None,
        home: 0,
        homes: vec![],
        stopped: None,
        there: None,
        useless: false,
        free: None,
        sites: 1,
        fields: default(),
        extend: extend::Extend {
            stage: Some((Stage { people: 74.0, dwellings: 9.0, days: 12.0 }, needs(1))),
            sides: 6,
            side: true,
            weak: false,
            team: away.then(|| extend::Team {
                who: "Ysolde et trois aides".into(),
                left: "Encore 2 jours, peut-être moins".into(),
                posts: 11,
                food: 14,
            }),
            people: people.collect(),
            told: Some((guess(9.0, 3), rations(9.0, 3))),
        },
    }
    .draw(p, kit);
    if away {
        let report = Report::Done { posts: vec![], cells: 92, wood: 32, water: 6, trees: Some(vec![1, 2]) };
        extend::told(&report, |id| Some(if id == 1 { "Chêne" } else { "Hêtre" }.into())).draw(p, kit);
    }
}

/// The crops to choose from, or wheat being painted.
fn fields(painted: bool) -> fields::Fields {
    use shared::farming::{Plant, Reach, Refusal};
    use shared::territory::Refusal::{NoStreet, Occupied};
    let game = sample::game();
    let plants = game.farming.crops.iter().map(|crop| fields::Line {
        id: crop.id,
        name: game.name("crop", crop.id.into(), 1).unwrap_or_default(),
        color: crate::grid::systems::plant_color(Plant::Crop(crop)),
    });
    let painting = painted.then(|| fields::Painting {
        plant: Some("Blé".into()),
        counts: vec![
            (Verdict::Field(Reach::Near), 6),
            (Verdict::Field(Reach::Far), 3),
            (Verdict::Refused(Refusal::Place(Occupied)), 1),
            (Verdict::Refused(Refusal::Place(NoStreet)), 2),
        ],
        under: Some(Refusal::Place(NoStreet)),
        promise: Some(fields::Promise {
            kilos: "1\u{a0}458 kg".into(),
            hours: Key::HoursAWeek.with(104),
            when: Key::Around.with("5 avril"),
            orchard: false,
            level: 7,
        }),
    });
    fields::Fields { kind: 0, plants: plants.collect(), painting }
}

fn people(p: &mut ChildSpawnerCommands, kit: &mut Kit, tab: usize, detail: usize) {
    use shared::EquipmentSlotEnum::*;
    // Colin has more to say of his life, Björn of his trade.
    let chosen = if detail == 1 || tab == people::TRAINING {
        4
    } else {
        2
    };
    let theme = kit.theme.clone();
    header(kit, GameView::People, Overlay::None).draw(p, kit);
    let game = sample::game();
    let everyone = everyone(&theme);
    people::People {
        tab,
        detail,
        filter: 0,
        sort: 0,
        trade: 0,
        wheel: sample::wheel(&game, &everyone, chosen),
        best_names: game
            .people
            .skills
            .keys()
            .filter_map(|id| Some((*id, game.name("skill", (*id).into(), 1)?)))
            .collect(),
        needs: Some(sample::needs()),
        trades: sample::trade_lines(&game, &everyone[chosen]),
        lesson: Some(sample::lesson()),
        tree: sample::family(&game, &everyone),
        muster: muster(&everyone),
        people: everyone,
        chosen,
        worn: vec![
            (MainHand, Some(sample::object("Marteau", 70.0, 80.0))),
            (OffHand, None),
            (Head, None),
            (Chest, Some(object::Object {
                changes: object::used(false, 50.0, 30.0),
                ..sample::object("Tunique de cuir", 50.0, 30.0)
            })),
            (Feet, None),
        ],
        open_slot: Some(0),
        choices: vec![
            sample::object("Marteau", 90.0, 100.0),
            object::Object {
                with: Some("Remi".into()),
                ..sample::object("Outils", 40.0, 10.0)
            },
        ],
        carried: vec![("Bois".into(), 12), ("Pain".into(), 3)],
        weight: 61.5,
    }
    .draw(p, kit);
}

fn domain(p: &mut ChildSpawnerCommands, kit: &mut Kit, tab: usize) {
    let theme = kit.theme.clone();
    header(kit, GameView::Domain, Overlay::None).draw(p, kit);
    let game = sample::game();
    let buildings = [
        (BuildingTypeEnum::AtelierCharpentier, 4.0, (1, 2)),
        (BuildingTypeEnum::Cuisine, 3.5, (1, 2)),
        (BuildingTypeEnum::Ecurie, 3.5, (1, 2)),
        (BuildingTypeEnum::Moulin, 4.0, (1, 2)),
        (BuildingTypeEnum::Forge, 3.5, (2, 2)),
        (BuildingTypeEnum::PlaceMarche, 3.5, (6, 8)),
    ];
    domain::DomainScreen {
        tab,
        sort: 0,
        dissolving: false,
        domain: Some(domain::Domain {
            name: "Bourg de Ribanes".into(),
            kind: OrganizationType::Town,
            emblem: None,
            people: 2340,
            room: 2520,
            upkeep: Default::default(),
            to_repair: Some(4),
        }),
        busy: 16,
        free: 1,
        buildings: buildings
            .into_iter()
            .map(|(kind, quality, lines)| domain::Building {
                cell: cell_at(0),
                name: Subject::Building(kind).name(&game),
                image: building(&theme, kind),
                quality,
                state: 4.0,
                lines,
                people: 1,
            })
            .collect(),
        lands: lands_screen(&theme, &game),
    }
    .draw(p, kit);
}

fn lands_screen(theme: &Theme, game: &crate::state::resources::GameDataCache) -> lands::Lands {
    use shared::territory::{Rank, conditions, hours_a_week};
    let built = [BuildingTypeEnum::Forge, BuildingTypeEnum::Moulin, BuildingTypeEnum::Cuisine, BuildingTypeEnum::Hospice];
    let parcel = |steps: i32, condition, kept: Option<&str>| lands::Parcel {
        cell: cell_at(0),
        home: steps == 0,
        condition,
        hours: hours_a_week(steps),
        kept: kept.map(Into::into),
        contestable: condition == 0,
    };
    let wishes = conditions(Rank::Town, 2340, &built.into());
    lands::Lands {
        conditions: wishes.iter().map(|one| lands::wish(one, |kind| Subject::Building(kind).name(game))).collect(),
        rises: None,
        falls: None,
        parcels: vec![
            parcel(0, 100, None),
            parcel(1, 100, Some("dans 5 j")),
            parcel(1, 60, Some("dans 2 j")),
            parcel(2, 35, None),
            parcel(3, 0, None),
        ],
        people: everyone(theme).into_iter().skip(1).collect(),
    }
}

fn production(p: &mut ChildSpawnerCommands, kit: &mut Kit, tab: usize, listed: bool) {
    let theme = kit.theme.clone();
    header(kit, GameView::Production, Overlay::None).draw(p, kit);
    let good = |id, name: &str, quantity, quality, fresh| object::Object {
        id,
        item: 1,
        name: name.into(),
        quantity,
        quality,
        fresh,
        ..default()
    };
    let items = |i: u64| {
        vec![
            object::Object { id: 10 * i + 1, masterwork: i == 0, ..sample::object("Marteau", 86.0, 70.0) },
            good(10 * i + 2, "Bois", 60, 60.0, None),
            good(10 * i + 3, "Blé", 45, 70.0, Some((92.0, 365.0))),
            good(10 * i + 4, "Pommes", 85, 50.0, Some((41.0, 2.4))),
            good(10 * i + 5, "Viande", 8, 65.0, Some((12.0, 0.6))),
            good(10 * i + 6, "Clous", 1200, 80.0, None),
        ]
    };
    production::Production {
        tab,
        listed,
        sort: 0,
        open: 0,
        tasks: tasks(&theme),
        stores: everyone(&theme)
            .into_iter()
            .take(3)
            .zip(0..)
            .map(|(person, i)| production::Store {
                farm: None,
                id: person.id,
                name: person.name,
                face: person.face,
                items: items(i),
            })
            .collect(),
        reserves: Some("47 jours".into()),
    }
    .draw(p, kit);
}

fn market(p: &mut ChildSpawnerCommands, kit: &mut Kit, tab: usize) {
    header(kit, GameView::Market, Overlay::None).draw(p, kit);
    market::Market { tab }.draw(p, kit);
}

fn book_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit, subject: Subject) {
    header(kit, GameView::Encyclopedia, Overlay::None).draw(p, kit);
    let game = sample::game();
    let index = book::entries(&game);
    let home = pages::Home {
        people: everyone(&kit.theme),
        stock: vec![(1, 24), (6, 3)],
        places: vec![(BuildingTypeEnum::Forge, cell_at(0))],
        rank: None,
    };
    let category = subject.category(&game);
    let mut counts = [0; pages::CATEGORIES.len()];
    index.iter().for_each(|entry| counts[entry.category] += 1);
    book::Book {
        category,
        counts,
        entries: index
            .into_iter()
            .filter(|entry| entry.category == category)
            .collect(),
        page: Some(pages::page(&game, &home, subject)),
        image: matches!(subject, Subject::Building(_))
            .then(|| building(&kit.theme, BuildingTypeEnum::Forge))
            .flatten(),
        searching: false,
    }
    .draw(p, kit);
}

fn messages_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    header(kit, GameView::Messages, Overlay::None).draw(p, kit);
    messages::Messages { tab: 0 }.draw(p, kit);
}

fn events_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    use crate::state::resources::{NotificationKind, PastEvent};
    header(kit, GameView::Map, Overlay::Events).draw(p, kit);
    let event = |message: &str, kind, hour: &str| PastEvent {
        message: message.into(),
        kind,
        hour: hour.into(),
    };
    events::Events {
        past: vec![
            event("Un renard à la ferme", NotificationKind::Error, "13 h 52"),
            event("Forge construite", NotificationKind::Success, "12 h 10"),
            event("Déplacement en cours", NotificationKind::Info, "11 h 30"),
        ],
        chosen: 0,
    }
    .draw(p, kit);
}

fn question_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit, refused: bool) {
    workshop_screen(p, kit);
    let lines = if refused {
        vec!["Renaud Vasseur refuse : son stress est à 64".into()]
    } else {
        vec![
            "Renaud Vasseur : fatigue 82, stress 64, 51 % plus lent, peut refuser (une fois sur cinq)"
                .into(),
            "Maël Lucas : fatigue 74, stress 22".into(),
            "Repos nécessaire : 9 h".into(),
        ]
    };
    question::Asked(shared::protocol::messages::OrderQuestionMsg { refused, lines }).draw(p, kit);
}

fn region_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    header(kit, GameView::Map, Overlay::Region).draw(p, kit);
    region::RegionPanel {
        tab: 3,
        domain: Some(("Bourg de Ribanes".into(), "Bourg", 2340, 2520)),
    }
    .draw(p, kit);
}

fn settings_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    header(kit, GameView::Settings, Overlay::None).draw(p, kit);
    settings::Settings {
        reduced: false,
        values: false,
        tint: 2,
        speed: Some(10),
        sky: [6, 0, 0],
    }
    .draw(p, kit);
}

fn parts_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    let theme = &kit.theme.clone();
    let line = |p: &mut ChildSpawnerCommands,
                tokens: &mut Assets<TokenMaterial>,
                look: Token,
                icon: &str,
                name: &str,
                text: &str| {
        let pointy = matches!(look.shape, Shape::Hexagon);
        let ink = if pointy {
            theme::ACCENT
        } else {
            theme::ON_ACTIVE
        };
        p.spawn(row(16.0)).with_children(|p| {
            let size = vec2(58.0, if pointy { 66.0 } else { 58.0 });
            let mut place = token(p, tokens, look, size);
            if !icon.is_empty() {
                place.with_child(theme.icon(icon, 30.0, ink));
            }
            p.spawn((
                column(0.0),
                children![
                    theme.bold(name, 16.0, theme::TEXT),
                    theme.text(text, theme::MUTED)
                ],
            ));
        });
    };

    let mut sheet = panel(
        p,
        &kit.fabrics,
        Node {
            height: px(698),
            ..spot(12.0, 11.0, 1256.0)
        },
    );
    let columns = Node {
        column_gap: px(30),
        padding: px(17).all(),
        ..default()
    };
    sheet.with_children(|p| {
        p.spawn(columns).with_children(|p| {
            let third = || Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                ..column(9.0)
            };
            let place = |shape, fill, frame| Token {
                shape,
                fill,
                frame,
                ..default()
            };
            p.spawn(third()).with_children(|p| {
                p.spawn(theme.title("La place prend la forme", 23.0));
                let pale = Color::srgb_u8(0xe8, 0xf0, 0xd4);
                let empty = place(Shape::Hexagon, theme::WELL, Some((theme::TEXT, 1.0)));
                line(
                    p,
                    &mut kit.tokens,
                    empty,
                    "",
                    "Vide",
                    "Hexagone pointe en haut, pour tout",
                );
                let person_token = face(theme, 0);
                line(
                    p,
                    &mut kit.tokens,
                    person_token,
                    "",
                    "Une personne",
                    "Elle remplit l’hexagone",
                );
                let beast = place(Shape::Circle, pale, None);
                line(
                    p,
                    &mut kit.tokens,
                    beast,
                    "vache",
                    "Une bête",
                    "La place devient ronde",
                );
                let goods = place(Shape::Square, theme::ACCENT, None);
                line(
                    p,
                    &mut kit.tokens,
                    goods,
                    "planches",
                    "Une ressource",
                    "La place devient carrée",
                );
                let hazard = place(Shape::Diamond, theme::ALERT, Some((theme::ACCENT, 1.0)));
                line(
                    p,
                    &mut kit.tokens,
                    hazard,
                    "flamme",
                    "Un aléa",
                    "La place est perdue",
                );
                let order = place(Shape::Hexagon, theme::WELL, Some((theme::ACCENT, 1.0)));
                line(
                    p,
                    &mut kit.tokens,
                    order,
                    "marteau",
                    "Ligne de production",
                    "En or",
                );
            });
            p.spawn(third()).with_children(|p| {
                p.spawn(theme.title("Un cadre seulement s’il parle", 23.0));
                let base = |i| face(theme, i);
                line(
                    p,
                    &mut kit.tokens,
                    base(2),
                    "",
                    "Tout va bien",
                    "Pas de cadre du tout",
                );
                let tired = Token {
                    frame: Some((theme::BAD, 0.35)),
                    ..base(1)
                };
                line(
                    p,
                    &mut kit.tokens,
                    tired,
                    "",
                    "Fatiguée",
                    "Le cadre orange se vide",
                );
                let hurt = Token {
                    health: 0.55,
                    ..base(4)
                };
                line(
                    p,
                    &mut kit.tokens,
                    hurt,
                    "",
                    "Blessé",
                    "Le portrait se vide par le haut",
                );
                let player = Token {
                    frame: Some((theme::ACCENT, 1.0)),
                    ..base(5)
                };
                line(p, &mut kit.tokens, player, "", "Un joueur", "Filet doré");
                let other = Token {
                    banner: Some(Color::srgb_u8(0x2d, 0x7a, 0x45)),
                    ..base(3)
                };
                line(
                    p,
                    &mut kit.tokens,
                    other,
                    "",
                    "D’un autre domaine",
                    "Sa couleur en bas du visage",
                );
            });
            p.spawn(third()).with_children(|p| {
                p.spawn(theme.title("Niveaux", 23.0));
                for (scale, value, name) in [
                    (Scale::Quality, 3.5, "Qualité"),
                    (Scale::State, 4.0, "État"),
                    (Scale::Satisfaction, 2.5, "Satisfaction"),
                ] {
                    p.spawn(row(16.0)).with_children(|p| {
                        level(p, theme, scale, value);
                        p.spawn(theme.bold(name, 16.0, theme::TEXT));
                    });
                }
                p.spawn(theme.title("L’encombrement", 23.0));
                for (value, color, name) in
                    [(0.35, theme::GOOD, "Calme"), (0.85, theme::BAD, "Foule")]
                {
                    p.spawn(column(3.0)).with_children(|p| {
                        p.spawn(theme.text(name, theme::MUTED));
                        gauge(p, value, color);
                    });
                }
                p.spawn(theme.title("Commandes", 23.0));
                p.spawn(row(14.0)).with_children(|p| {
                    switch(p, true);
                    switch(p, false);
                    counter(p, theme, 20);
                });
                p.spawn(row(8.0)).with_children(|p| {
                    button(p, theme, ButtonLook::Main, None, "Bâtir", 1.0);
                    button(p, theme, ButtonLook::Quiet, Some("retour"), "Reculer", 1.0);
                    button(p, theme, ButtonLook::Active, None, "Choisi", 1.0);
                });
                tabs(
                    p,
                    theme,
                    &[
                        ("pers", "Détail"),
                        ("liste", "Liste"),
                        ("assiette", "Besoins"),
                    ],
                    1,
                    Choice,
                );
                p.spawn(row(8.0)).with_children(|p| {
                    tag(p, theme, "demain");
                    badge(p, theme, "12");
                    p.spawn(theme.text(Key::Unknown, theme::MUTED));
                });
            });
        });
    });
}
