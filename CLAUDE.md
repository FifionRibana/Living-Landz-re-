# Living Landz

MMO de stratégie sur carte hexagonale, en Rust et **Bevy 0.18.1** (le `Cargo.toml` fait foi).

- `crates/client` : rendu, caméra, interface.
- `crates/server` : monde, actions, base PostgreSQL, HTTP.
- `crates/shared` : types, messages, grille.

La direction du rendu et de l'interface est dans `docs/direction/`. Commence par `PROMPT.md`. `interface/charte.md` l'emporte sur les captures.
Les maisons sont décrites dans `docs/maisons/regles.md`, les bâtiments dans `docs/batiments/regles.md` et `assets/data/batiments.json`.

## Commandes

| Commande | Rôle |
|---|---|
| `cargo check-ymir` | Contrôle la carte Ymir, sans base ni client |
| `cargo clear-ymir` | Vide le monde en base |
| `cargo globals-ymir` | Génère terrain, mer et lacs |
| `cargo plant-ymir` | Replante toutes les cases connues, sans toucher aux bâtiments |
| `cargo server-ymir` | Lance le serveur |
| `cargo client-ymir` | Lance le client |
| `cargo vitrine` | Montre l'interface sans serveur, flèches pour changer d'écran |
| `cargo vitrine -- --images` | Enregistre chaque écran dans `target/vitrine` |
| `cargo vitrine -- --houses` | Montre douze maisons du kit, la molette zoome (`--images` les enregistre) |
| `cargo vitrine -- --buildings` | Montre les 47 bâtiments et une forge sous douze angles, les chantiers, les fumées et la neige, les flèches changent de page (`--images` les enregistre) |
| `cargo vitrine -- --trees` | Montre les arbres de neuf paysages, la molette zoome, les flèches changent la saison (`--images` les enregistre) |
| `cargo vitrine -- --beasts` | Montre les 21 bêtes, six scènes et des troupeaux qui marchent avec leurs traces, la molette zoome, les flèches changent de page (`--images` les enregistre, `--bench` donne le temps d’une image avec 300 bêtes) |
| `cargo vitrine -- --fields` | Montre les champs dessinés par le sol, leurs haies et les vergers, la molette zoome, les flèches changent de paysage (`--images` les enregistre, `--bench` donne le temps d’une image) |

`clear` efface les cases, les arbres et l'exploration de **toutes** les cartes.

Tests, paquet par paquet :

```
cargo test --release -p client --bin client
cargo test --release -p server
cargo test --release -p shared
```

Sous Linux, ajoute `--features bevy/x11`.
Les tests des biens, des champs, des bêtes et des combats (`crates/server/tests`) créent leur propre base puis la suppriment : `TEST_DATABASE_URL=postgres://postgres:…@localhost/postgres` dit où. Sans elle, ils ne testent rien.

## Repères

- 1 unité du monde = 1 mètre sur une carte Ymir. Une case en fait 62 d'un centre à l'autre. Les dessins gardent leur propre échelle, une case de 43 m.
- Monde : x vers l'est, y vers le nord. La ligne 0 de tout tampon est le **sud**, comme chez Ymir. Seuls les PNG d'Azgaar se retournent. L'interface de Bevy a y vers le bas.
- Un point Ymir est le centre d'une cellule : `TerrainGlobalData::cell_to_world`.
- Le terrain, la mer et les lacs passent par HTTP, le reste par lightyear.
- Les biens sont des piles, chacune à un seul endroit : une personne, un bâtiment ou une case. Seul `transfer` (`database/tables/goods.rs`) écrit dans leur table, et `wear_out`, `mend` et `remake` pour l'état d'un objet. `upkeep.rs` répare les objets et use les bâtiments, `keeping.rs` et `spoil` font passer les denrées. Ce que les gens portent (`equipment.rs`) reste au seigneur, qui le prête. La qualité va de 0 à 100.
- Les champs sont dans `farming.fields`, une ligne par case. Rien ne tourne pour eux : `Field::pass` (`shared/src/farming`) les amène à l'heure voulue, jour par jour. Cultures et réglages viennent de `tools/game_seed/data/cultures.json`.
- Les bêtes sauvages sont comptées par zone de 24 × 24 cases, une ligne par espèce (`wildlife.populations`). Une zone jamais vue n'a pas de ligne : elle vaut ce que la terre nourrit. `open_zone` (`server/src/wildlife`) rattrape les jours passés. Près des gens et de leurs terres, la zone s'éveille : ses bêtes marchent en troupeaux, en mémoire (`Wilds`), et `Keeper` les écrit toutes les dix minutes et sur Ctrl+C. La ligne de la zone compte aussi les bêtes des troupeaux. `DEV_HOUR=22` choisit leur heure, `DEV_WOLF_MOON=true` leur donne la Lune des Loups chaque nuit (sinon trois nuits autour d'une pleine lune sur six, `is_wolf_moon`). Réglages dans `tools/game_seed/data/betes.json`. Un joueur ne reçoit que les troupeaux que ses gens voient et les traces que ses chasseurs et ses éclaireurs lisent (`Keeper::show`) : l'espèce, le nombre, la case, jamais une bête seule. Le client les place (`rendering/beasts`), et toutes tiennent dans un seul maillage.
- Ce que les bêtes font aux gens est dans `shared/src/wildlife/deeds.rs` : vols (`Flock`, `Guard`), dégâts, rencontres (`meet`). Un cheptel est un nombre par bâtiment (`wildlife.livestock`), une visite une ligne par nuit et par lieu (`wildlife.raids`), la part mangée d'une récolte est dans `farming.fields.eaten`. `Wilds` décide, `Keeper` écrit, `server/src/guarding.rs` pose les clôtures et fait rentrer les gens. Un troupeau ne s'éloigne pas à plus de 13 cases de son gîte. Une rencontre (`Meeting`) est l'endroit où un combat pourra commencer.
- Le moteur de combat est dans `shared/src/combat`, sans base ni horloge. `Fight::step` avance jusqu'à ce qu'il faille un choix (`plan`, `order`, `react`), et `Fight::act` résout toute action, par tours ou en continu. Un `Fight` enregistré puis relu continue à l'identique : d'où `float_roundtrip` dans `serde_json`. Chiffres et phrases dans `tools/game_seed/data/combat.json`. Le client ne calcule rien.
- Les combats contre les bêtes sont dans `server/src/fights.rs` : une tâche et une file de choix par combat, à part de la file des demandes. `muster.rs` arme les gens, `ending.rs` écrit d'un seul coup blessures, stress, usure, butin, fiche et message. L'état est en base à chaque tour fini (`combat.fights.state`) et `resume` le reprend au démarrage ; un état illisible libère tout le monde. Au combat, `check_no_fight` refuse travail, départ et changement d'arme. Une blessure s'applique par `Worker::pace`. `DEV_ENCOUNTER=wolf` (ou `bear`) provoque une rencontre trente secondes après l'arrivée du joueur, si quelqu'un est dehors.
- Un duel (`server/src/fights/duel.rs`) passe par la même tâche, avec deux joueurs, un par camp. `Session::view` montre à chacun ce qu'il a le droit de savoir : ce qu'un joueur dit n'est renvoyé qu'à lui, l'autre ne doit pas même apprendre qu'il a choisi. Il va toujours par tours, s'arrête à `duel_stops_at` de la vie (`Fighter::floor`) et laisse au pire une blessure légère. Un joueur absent suit sa posture. Les seigneurs des autres joueurs sont répliqués (`LordPosition`, `LordLook`) et dessinés par `client/src/ui/screens/lords.rs`.
- Où l'on a le droit de poser quoi que ce soit : `shared/src/territory/placement.rs` (`place` avant de bâtir, `lay` pour une rue, `is_isolated` pour ce qui est debout), chiffres et phrases dans `tools/game_seed/data/territoire.json`. Le serveur s'en sert pour refuser (`server/src/siting.rs`), le client pour montrer les cases vertes et la raison (`ui/screens/places.rs`). N'écris jamais une seconde règle. Un tronçon de rue peut relier deux cases qui ne se touchent que par un coin. `DomainMsg` dit à un joueur ses cases, celles des voisins, ses bâtiments sans rue (75 %) et ses marchés.
- Le monde est découpé en parcelles d'une centaine de cases, tirées d'un secret rangé en base (`organizations.parcel_secret`) : `server/src/world/territory/parcels.rs`. Perdre ce secret, c'est perdre le découpage. Ni lui, ni la forme d'une parcelle que personne ne tient ne doivent partir vers le client. Fonder prend une parcelle entière (`claim_home`), ou rien ; une parcelle dont un domaine tient une seule case ne se fonde plus (`holder_near`). Les domaines d'avant gardent leurs cases.
- Agrandir le domaine, c'est envoyer une équipe marcher autour d'une parcelle (`server/src/surveys.rs`, tables `organizations.surveys` et `survey_members`, chiffres dans `territoire.json`). La base ne garde que le nombre de bornes et l'heure de la suivante ; `world/territory/walk.rs` retrouve le trajet, et `advance_surveys` rattrape un arrêt. `ExpansionMsg` ne porte que les bornes posées : jamais la forme, le nombre de cases ni l'heure de fin, et l'annonce (`Expansion::guess`) ne lit pas la parcelle. Les gens de l'équipe ne sont sur aucune case, ils mangent leurs vivres, et `check_here` refuse tout ordre qui les vise. `DEV_SURVEY=true` lève les conditions.
- Garder une parcelle et monter en rang : règles pures dans `shared/src/territory/keeping.rs` (`Keep`) et `rank.rs` (`conditions`, `Climb`), serveur dans `server/src/standing.rs`, écran `ui/screens/lands.rs`. Rien ne tourne pour l'état d'une parcelle : il se calcule depuis `seen_at`, comme un champ. La garde (`WorkOrder::Guard`) est un ordre qui se répète ; ses heures vont à la parcelle la plus pressée, à la fin de la ronde. Une parcelle à zéro reste à son maître jusqu'à ce qu'une équipe d'un voisin en fasse le tour (`surveys.rs::claim`). Le rang est `organization_type_id` : 1 hameau, 2 village, 3 bourg (`Town`), 4 ville (`City`), 10 cité (`Metropolis`) ; passe par `Rank::of`, jamais par le numéro. `StandingMsg` dit au joueur son rang, ce qui manque et l'état de ses parcelles.
- Une alerte par sujet, quel que soit le nombre : `alerts.rs`. La fiche d'un objet est dans `object.rs`.
- `GameView` et `Overlay` (`states.rs`) pilotent les écrans.
- Les batailles de groupes ont leur moteur dans `shared/src/combat/groups.rs` : `Battle::step` avance jusqu'à ce qu'il faille des ordres (`plan`) ou une réaction (`react`), et les 160 batailles de `tests/data/groups.json` sont celles de `groupes.py`. `Battle::new` étale un groupe (une case pour huit personnes, trois au plus, `groups.spread`), `Battle::on_one_cell` fait comme la référence. `likely_order` ne tire aucun dé.
- Côté serveur, `fights/bands.rs` forme les groupes (`combat.groups`, `combat.group_members`) et les range sur leurs cases, `battle.rs` tient les horloges et dit à chacun ce qu'il peut savoir (`Clash::view` : jamais les ordres de l'autre, ni qui se cache), `toll.rs` tire les morts et les blessés parmi les membres. Un seigneur n'y meurt jamais. `tables/troops.rs::ground_around` lit l'abri de chaque case dans ce qui y est vraiment. Personne ne change de case : chacun rentre d'où il vient. `DEV_RAID=40` amène quarante pillards trente secondes après l'arrivée du joueur, si des groupes sont près de son seigneur. Écrans : `ui/screens/battle.rs`, `troops.rs`.

## Conventions

- KISS : du code court, sans abstraction pour plus tard. Noms et commentaires en anglais, textes affichés en français.
- Commits `FEAT: …` ou `FIX: …`, un sujet chacun. Rendu et interface séparés. Compile et teste avant.
- Pas de storage buffer dans les shaders. Aucune entité ni matériau par case quand un lot suffit.
- `.env` reste hors de Git ; `.env.example` en donne la forme.
- `assets/maps` et les dossiers `captures/` restent hors de Git.
