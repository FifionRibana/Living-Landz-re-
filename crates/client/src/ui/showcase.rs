//! The interface without a server, on sample data that lives only here.
//!
//! `cargo vitrine` opens it, the left and right arrows change screen.
//! `cargo vitrine -- --images` saves every screen to `target/vitrine`, then quits.

use bevy::prelude::*;
use bevy::render::view::window::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::window::WindowResolution;

use super::fabric::{FabricPlugin, Fabrics};
use super::text::Key;
use super::theme::{self, Theme};
use super::widgets::*;

type Draw = fn(&mut ChildSpawnerCommands, &mut Kit);

/// File name, fabric tint, content.
const SCREENS: [(&str, f32, Draw); 3] = [
    ("01_fiche", 0.3, sheet_screen),
    ("02_composants", 0.0, parts_screen),
    ("03_tableau", 0.3, table_screen),
];

/// Emblem of Ribanes, the captures' domain.
const EMBLEM: [Srgba; 2] = [
    Srgba::rgb(184.0 / 255.0, 50.0 / 255.0, 58.0 / 255.0),
    Srgba::rgb(0.878, 0.627, 0.184),
];

struct Kit<'a> {
    theme: &'a Theme,
    fabrics: &'a Fabrics,
    tokens: &'a mut Assets<TokenMaterial>,
}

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
    .add_plugins((FabricPlugin, WidgetsPlugin))
    .insert_resource(ClearColor(Color::srgb_u8(0xdc, 0xe4, 0xe0)))
    .init_resource::<Current>()
    .add_systems(Startup, |mut commands: Commands| {
        commands.spawn(Camera2d);
    })
    .add_systems(Update, draw.run_if(resource_changed::<Current>));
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
    current: Res<Current>,
    mut wait: Local<Option<Timer>>,
) {
    let wait = wait.get_or_insert_with(|| Timer::from_seconds(3.0, TimerMode::Once));
    if current.is_changed() {
        wait.reset();
    }
    if !wait.tick(time.delta()).just_finished() {
        return;
    }
    std::fs::create_dir_all("target/vitrine").expect("cannot create target/vitrine");
    let path = format!("target/vitrine/{}.png", SCREENS[current.0].0);
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path))
        .observe(
            |_: On<ScreenshotCaptured>,
             mut current: ResMut<Current>,
             mut exit: MessageWriter<AppExit>| {
                if current.0 + 1 == SCREENS.len() {
                    exit.write(AppExit::Success);
                } else {
                    current.0 += 1;
                }
            },
        );
}

fn draw(
    mut commands: Commands,
    mut theme: ResMut<Theme>,
    fabrics: Res<Fabrics>,
    mut tokens: ResMut<Assets<TokenMaterial>>,
    current: Res<Current>,
    old: Query<Entity, With<Root>>,
) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let (_, tint, content) = SCREENS[current.0];
    theme.fabric = theme::fabric_color(EMBLEM[0], EMBLEM[1], tint);
    let mut kit = Kit {
        theme: &theme,
        fabrics: &fabrics,
        tokens: &mut tokens,
    };
    commands
        .spawn((
            Root,
            Node {
                width: percent(100),
                height: percent(100),
                ..default()
            },
        ))
        .with_children(|p| content(p, &mut kit));
}

fn at(left: f32, top: f32, width: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(left),
        top: px(top),
        width: px(width),
        ..default()
    }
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

fn person(theme: &Theme, i: usize) -> Token {
    Token {
        image: portrait(theme, FACES[i % FACES.len()]),
        ..default()
    }
}

/// Capture 03: a building's sheet, next to the header, the map buttons and an alert.
fn sheet_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    let theme = kit.theme;
    p.spawn((
        MaterialNode(kit.fabrics.header.clone()),
        Node {
            height: px(62),
            padding: px(12).horizontal(),
            ..at(0.0, 0.0, 1280.0)
        },
        children![(row(0.0), children![theme.title("Bourg de Ribanes", 24.0)])],
    ));
    p.spawn(Node {
        column_gap: px(8),
        ..at(12.0, 71.0, 400.0)
    })
    .with_children(|p| {
        for (icon, key) in [
            ("region", Key::Region),
            ("marteau", Key::Works),
            ("liste", Key::Todo),
        ] {
            let mut b = button(p, theme, ButtonLook::Map, Some(icon), key.fr(), 0.0);
            if key == Key::Todo {
                b.with_children(|p| {
                    badge(p, theme, "6");
                });
            }
        }
    });
    p.spawn(at(12.0, 140.0, 392.0)).with_children(|p| {
        alert(
            p,
            theme,
            kit.fabrics,
            "renard",
            "Un renard à la ferme",
            "Deux poules perdues, il rôde encore.",
            ["Envoyer Odon", "Autres choix"],
        );
    });
    p.spawn(Node {
        column_gap: px(10),
        ..at(12.0, 638.0, 700.0)
    })
    .with_children(|p| {
        for (i, hour) in ["16 h", "demain", "18 h", "22 h"].into_iter().enumerate() {
            p.spawn(Node {
                align_items: AlignItems::Center,
                ..column(3.0)
            })
            .with_children(|p| {
                let frame = (i == 2).then_some((theme::BAD, 0.4));
                token(
                    p,
                    kit.tokens,
                    Token {
                        frame,
                        ..person(theme, i)
                    },
                    vec2(43.0, 49.0),
                );
                tag(p, theme, hour);
            });
        }
    });

    panel(p, kit.fabrics, at(786.0, 71.0, 380.0)).with_children(|p| {
        p.spawn(row(10.0)).with_children(|p| {
            p.spawn((
                ImageNode::new(theme.image("sprites/buildings/carpenter_workshop_01.png")),
                Node {
                    width: px(46),
                    ..default()
                },
            ));
            p.spawn(Node {
                flex_grow: 1.0,
                ..column(-4.0)
            })
            .with_children(|p| {
                p.spawn(theme.title("Charpenterie", theme::TITLE));
                p.spawn((
                    row(5.0),
                    children![
                        theme.icon("place", 15.0, theme::MUTED),
                        theme.text("4", theme::MUTED)
                    ],
                ));
            });
            button(p, theme, ButtonLook::Quiet, Some("entrer"), "", 0.0)
                .insert(Tooltip("Entrer".into()));
            close_button(p, theme);
        });
        well(
            p,
            Node {
                height: px(44),
                padding: px(12).horizontal(),
                ..row(14.0)
            },
        )
        .with_children(|p| {
            level(p, theme, Scale::Quality, 3.5);
            level(p, theme, Scale::State, 3.0);
            p.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            p.spawn(theme.icon("joie", 18.0, theme::GOOD));
            p.spawn(theme.bold("+1", 14.0, theme::GOOD));
            p.spawn(theme.icon("stress", 18.0, theme::BAD));
            p.spawn(theme.bold("+1", 14.0, theme::BAD));
        });
        tabs(
            p,
            theme,
            &[
                ("hache", ""),
                ("clous", "Clous"),
                ("epee", "Épée"),
                ("fers", "Fers"),
            ],
            0,
            Choice,
        );
        p.spawn(theme.title("Hache", 23.0));
        rule(p);
        segmented(p, theme, &["Une fois", "En boucle", "Garder 20"], 0, Choice);
        p.spawn(row(12.0)).with_children(|p| {
            counter(p, theme, 1);
            p.spawn(theme.icon("etoile", 16.0, theme::TEXT));
            p.spawn(theme.bold("87", 16.0, theme::TEXT));
            button(p, theme, ButtonLook::Main, None, "Lancer", 1.0);
        });
    });
}

/// Capture 95: tokens and levels, plus the remaining parts.
fn parts_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    let theme = kit.theme;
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
        kit.fabrics,
        Node {
            height: px(698),
            ..at(12.0, 11.0, 1256.0)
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
                    kit.tokens,
                    empty,
                    "",
                    "Vide",
                    "Hexagone pointe en haut, pour tout",
                );
                let person_token = person(theme, 0);
                line(
                    p,
                    kit.tokens,
                    person_token,
                    "",
                    "Une personne",
                    "Elle remplit l’hexagone",
                );
                let beast = place(Shape::Circle, pale, None);
                line(
                    p,
                    kit.tokens,
                    beast,
                    "vache",
                    "Une bête",
                    "La place devient ronde",
                );
                let goods = place(Shape::Square, theme::ACCENT, None);
                line(
                    p,
                    kit.tokens,
                    goods,
                    "planches",
                    "Une ressource",
                    "La place devient carrée",
                );
                let hazard = place(Shape::Diamond, theme::ALERT, Some((theme::ACCENT, 1.0)));
                line(
                    p,
                    kit.tokens,
                    hazard,
                    "flamme",
                    "Un aléa",
                    "La place est perdue",
                );
                let order = place(Shape::Hexagon, theme::WELL, Some((theme::ACCENT, 1.0)));
                line(
                    p,
                    kit.tokens,
                    order,
                    "marteau",
                    "Ligne de production",
                    "En or",
                );
            });
            p.spawn(third()).with_children(|p| {
                p.spawn(theme.title("Un cadre seulement s’il parle", 23.0));
                let base = |i| person(theme, i);
                line(
                    p,
                    kit.tokens,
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
                    kit.tokens,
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
                    kit.tokens,
                    hurt,
                    "",
                    "Blessé",
                    "Le portrait se vide par le haut",
                );
                let player = Token {
                    frame: Some((theme::ACCENT, 1.0)),
                    ..base(5)
                };
                line(p, kit.tokens, player, "", "Un joueur", "Filet doré");
                let other = Token {
                    banner: Some(Color::srgb_u8(0x2d, 0x7a, 0x45)),
                    ..base(3)
                };
                line(
                    p,
                    kit.tokens,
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

/// Capture 20: a sortable table that scrolls.
fn table_screen(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    let theme = kit.theme;
    const COLUMNS: [(&str, f32); 5] = [
        ("Nom", 230.0),
        ("Métier", 160.0),
        ("Travail", 300.0),
        ("Le meilleur en", 200.0),
        ("Santé", 90.0),
    ];
    let people = [
        (
            "Anselme",
            "Soldat",
            "Garde l’entrepôt",
            "Combat rapproché 9",
            "92",
        ),
        ("Aude", "Marchande", "Tient le marché", "Commerce 12", "95"),
        (
            "Berthe",
            "Cuisinière",
            "Prépare la soupe du soir",
            "Cuisine 12",
            "84",
        ),
        ("Björn", "Forgeron", "Forge des haches", "Forge 17", "92"),
        (
            "Colin",
            "Apprenti",
            "Se fait soigner",
            "Charpenterie 5",
            "63",
        ),
        (
            "Émeric",
            "Musicien",
            "Joue de la vielle",
            "Lutherie 14",
            "99",
        ),
    ];
    panel(
        p,
        kit.fabrics,
        Node {
            height: px(640),
            ..at(12.0, 70.0, 1256.0)
        },
    )
    .with_children(|p| {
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
        p.spawn(Node {
            flex_grow: 1.0,
            ..column(0.0)
        })
        .with_children(|p| {
            table_header(p, theme, &COLUMNS, 0, Choice);
            scroll_list(p, "gens").with_children(|p| {
                for i in 0..24 {
                    let (name, job, work, best, health) = people[i % people.len()];
                    table_row(p).with_children(|p| {
                        cell(p, COLUMNS[0].1).with_children(|p| {
                            token(p, kit.tokens, person(theme, i), vec2(43.0, 49.0));
                            p.spawn(theme.bold(name, 16.0, theme::TEXT));
                        });
                        cell(p, COLUMNS[1].1).with_child(theme.text(job, theme::MUTED));
                        cell(p, COLUMNS[2].1).with_child(theme.text(work, theme::TEXT));
                        cell(p, COLUMNS[3].1).with_child(theme.bold(best, 15.0, theme::TEXT));
                        cell(p, COLUMNS[4].1).with_child(theme.text(health, theme::TEXT));
                    });
                }
            });
        });
    });
}
