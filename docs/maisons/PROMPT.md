# Living Landz : les maisons, un kit au lieu d'images

Tu es développeur Rust et Bevy senior. Tu travailles sur le client de Living Landz, un MMO de stratégie sur carte hexagonale (`crates/client`, `crates/server`, `crates/shared`).

**Le but :** remplacer, sur la carte, l'image d'îlot posée au milieu de la case par de vraies petites maisons. Elles sont pliées par le client à partir d'un atlas de pièces plates, rangées le long des rues à n'importe quel angle, et elles prennent la couleur des matériaux du chantier.

Les dessins existent déjà, et une version de référence en Python marche. **Ton travail est de la porter en Rust, pas de réinventer un style.**

## À lire d'abord

Tout est dans `docs/maisons/` :

- `regles.md` : les décisions de jeu, les pièces, les calculs. **C'est la référence.**
- `captures/` : le résultat visé. Regarde-les avant de commencer.
- `atlas/` : cinq images, une par niveau de mipmap, et `atlas.json`. À ranger dans `assets/` au moment de s'en servir.
- `reference/maison.py` : plie une maison. `reference/rangement.py` : décide où vont les maisons d'une case. `reference/essai.py` : vérifie les règles et redessine les captures.
- `reference/atlas.py` : peint l'atlas. À relancer pour ajouter un matériau.

Ne copie ni `captures/` ni `reference/` ailleurs dans le dépôt.

## Ce que j'ai constaté dans le code

Lu le 30 décembre 2026 sur `origin/238-p3-c-calibrate-world-units-to-metres-from-the-manifest`. Vérifie que c'est toujours vrai.

- Bevy est en **0.18.1**. Le client vise le bureau et le WebGL : pas de storage buffer.
- `spawn_building` (`rendering/terrain/systems.rs`) pose un `Sprite` par bâtiment, au centre de la case, large de `2 × HEX_SIZE`.
- `BuildingTypeEnum` a déjà les douze niveaux d'habitation, de `HuttePalierI` (1310) à `ComplexeUrbain` (1342). Seule la chaumière est proposée dans le menu.
- Les arbres montrent la voie : un maillage par chunk, un matériau `Opaque`, et une profondeur par sommet, `z = -y × 0.0001`. Les maisons suivent le même principe.
- **Le client ne reçoit pas le tracé des rues**, seulement leur image (`RoadChunkSdfData`). Mais `RoadSegmentData` existe dans `shared`, et le serveur sait déjà le remplir (`to_network_data`).
- Une case n'a pas de matériaux, ni en base, ni dans les messages.

## Lot 0 : comprendre, sans écrire de code

1. Lis les documents et lance `essai.py`. Lis le code des arbres, des bâtiments et des routes.
2. Regarde où en est le chantier rendu et interface (`docs/direction/`), s'il est présent. Il touche aux mêmes fichiers : propose la branche de départ.
3. Donne-moi un plan court : les fichiers, l'ordre des commits, les risques, tes questions. **Attends mon accord.**

## Lot 1 : plier une maison

- L'atlas est chargé avec ses cinq niveaux de mipmap dans une seule texture. Bevy ne les fabrique pas pour un PNG : assemble-les au chargement.
- Une fonction pure transforme la description d'une maison en sommets. Pas d'entité, pas d'accès au monde. Teste-la.
- Une vitrine, sans serveur, montre douze maisons à douze angles. Compare-la à `1_douze_angles.png`.

## Lot 2 : une case, un chunk

- Un seul maillage de maisons par chunk, un seul matériau pour tous. Il est refait quand une case du chunk, ou une case voisine, change.
- La profondeur de chaque sommet est celle **du point du sol sous lui**. Avec ça, aucun tri n'est nécessaire, et les arbres passent bien devant et derrière.
- Les ombres sont un second maillage, à plat sur le sol, dessiné avant les maisons. Deux ombres qui se croisent ne s'additionnent pas.
- Les types 1310 à 1342 passent par le kit. Tous les autres bâtiments gardent leur image.
- Sans rue connue, une case range ses maisons librement : c'est déjà jouable.

## Lot 3 : les rues

- Le serveur envoie les tracés du chunk **et de la bordure voisine**, à l'ouverture et à chaque nouvelle route. Montre-moi le changement de message avant de l'écrire.
- Porte `rangement.py`, avec ses trois vérifications en tests : une case ne dépend que d'elle et de ses six voisines ; une maison ne disparaît jamais quand le niveau monte ; aucun chevauchement, même entre deux cases.

## Lot 4 : les matériaux et la graine

En attendant que le serveur les connaisse, le client prend un matériau par défaut selon le palier, et la graine vient de l'identifiant du bâtiment. Mets ce choix **dans une seule fonction**, facile à remplacer.

Les vraies données (un matériau de murs, un de toit, une graine par case) demandent de toucher à la base. Une analyse de la structure est prévue à part (`docs/architecture/`) : propose le changement, ne l'écris pas.

## Lot 5 : l'accord avec le terrain

- `accorder`, de `rendu_carte.wgsl`, sur les maisons, avec les mêmes réglages que pour les arbres. Enseignes, auvents et fenêtres allumées gardent leur couleur.
- La neige : les toits enneigés sont déjà dans l'atlas. Dis-moi ce qu'il manque au client pour savoir qu'il neige.
- De très loin, les maisons s'effacent. Propose le seuil, je choisirai à l'écran.

## Les pièges déjà vus

- **La précision de la profondeur.** Loin de l'origine, sur une carte Ymir, deux surfaces très proches peuvent scintiller. Essaie à plusieurs centaines de milliers d'unités, pas seulement près de zéro.
- **Le pied des arbres.** Leur profondeur est prise au centre de l'image, pas au pied du tronc. À côté d'une maison, l'ordre sera faux : corrige-le dans le même lot.
- **Gauche et droite.** Chaque pièce de mur existe en deux versions. Ne remplace jamais l'une par le miroir de l'autre : la lumière et l'épaisseur des fenêtres seraient à l'envers.
- **Le hasard.** N'utilise pas `StdRng` pour placer les maisons : sa suite peut changer d'une version à l'autre. Porte la fonction `alea`.
- **L'échelle.** Les maisons sont dessinées pour une case de 43 m. Sur Ymir, le code en donne 62. Garde un seul réglage, en mètres par case, et demande-moi la valeur.
- **Le zoom.** Au plus près, le jeu montre 2,5 pixels par mètre : une maison fait une trentaine de pixels. Les détails des captures 1 et 2 se verront si on autorise un zoom deux à quatre fois plus proche. Montre-moi les deux.

## Façon de travailler

- KISS : du code court, dans son propre dossier (`rendering/houses/`), sans abstraction pour plus tard. Noms et commentaires en anglais, comme dans le dépôt.
- Un sujet par commit, au format du dépôt (`FEAT: …`, `FIX: …`). Ne pousse rien et ne fusionne rien sans mon accord.
- Compile et teste avant chaque commit. Mesure le temps de fabrication d'un chunk et le nombre de triangles : la cible est de 60 images par seconde, avec un millier de maisons à l'écran.
- Garde mes images d'îlot et de bâtiments : elles servent dans les menus, les fiches et l'encyclopédie.
- Arrête-toi à la fin de chaque lot : ce qui est fait, ce que tu n'as pas pu vérifier, ce que je dois regarder.

## Hors sujet pour l'instant

Ateliers à l'échelle, palais, temples, murailles, quartiers à style, incendie et ruines. N'écris rien pour eux, mais dis-moi si un choix leur ferme la porte.

Commence par le lot 0.
