# Les maisons : règles, pièces, calculs

Décisions prises pendant la refonte (planches « Bâtir »). **G** : GDD. **O** : décidé par O'Brian. **P** : proposition, à confirmer.

## Qui décide de quoi

| Ce qu'on voit | Ce qui décide | |
|---|---|---|
| Couleur et dessin des murs | le matériau des murs, choisi au chantier | O |
| Couleur et pente du toit | le matériau du toit | O |
| Nombre de maisons, étages | le niveau de la case, de 1 à 12 | G |
| Rez-de-chaussée (boutique, atelier, arcade…) | le joueur, à partir du palier III ; au hasard tant qu'il n'a rien choisi | G, P |
| Angle | la rue, au degré près | O |
| Taille, sens du toit, lucarnes | le hasard, fixé une fois pour toutes | O |

- Ni la région, ni un style, ni le hasard ne changent la couleur d'un matériau.
- Une case garde les matériaux du jour où elle a été bâtie.
- Une maison ne bouge jamais. Quand la case monte de niveau, des maisons s'ajoutent, et les anciennes changent peu à peu.
- Le serveur retient la case, le niveau, deux matériaux et une graine. Le client fabrique le reste, pareil pour tout le monde.
- Les maisons ne sont pas des entités. On clique sur la case.

## Les niveaux

| Palier | Niveaux | Types dans le code | Habitants par case (GDD) | Habitants dans le code |
|---|---|---|---|---|
| I, chaumières | 1 à 3 | 1310 à 1312 | 10, 17, 28 | 10, 18, 28 |
| II, colombage | 4 à 6 | 1320 à 1322 | 45, 70, 105 | 42, 62, 88 |
| III, pierre | 7 à 9 | 1330 à 1332 | 150, 210, 285 | 125, 175, 240 |
| IV, urbain | 10 à 12 | 1340 à 1342 | 370, 460, 555 | 330, 435, 555 |

Le GDD fait foi : le code est à corriger, dans un commit à part.

## Les matériaux

- **Murs** : `calcaire`, `gres`, `basalte`, `granite`, `brique`, `bois`, `colombage`.
- **Toits** : `tuile`, `ardoise`, `chaume`, `bardeau`. Chacun a sa pente.
- Soit 28 maisons différentes par leur seule matière.
- Par défaut, en attendant le serveur (**P**) : bois et chaume au palier I, colombage et tuile au II, grès et tuile au III, calcaire et ardoise au IV.

## L'atlas

2048 × 2048, 198 cellules, 16 pixels par mètre. `atlas.json` donne, pour chaque cellule, son coin haut-gauche en pixels et sa taille en mètres. Aucune transparence : tout est opaque.

Les fichiers `atlas_16`, `_8`, `_4`, `_2` et `_1` sont les cinq niveaux de mipmap. Chacun est redessiné à son échelle : de loin, une fenêtre redevient un petit rectangle. Chaque cellule a 8 pixels de marge, bords prolongés ; au dernier niveau, un léger débordement est possible.

| Cellule | Taille en mètres | Emploi |
|---|---|---|
| `{mur}/rez/{g,d}` | 17,5 × 3 | rez-de-chaussée, 7 travées de 2,5 m |
| `{mur}/etage/{g,d}` | 17,5 × 2,7 | un étage à fenêtres |
| `{mur}/plein/{g,d}` | 17,5 × 2,7 | un étage presque aveugle |
| `{mur}/rez_t`, `etage_t` | comme ci-dessus | la même, avec l'ombre du toit : pour le dernier étage |
| `{mur}/arcade/{g,d}` | 17,5 × 3 | 5 arches de 3,5 m |
| `{mur}/porte`, `boutique`, `atelier`, `passage`, `remise` | 2,5 · 6 · 6 · 5 · 5 × 3 | la pièce du rez-de-chaussée sur rue |
| `{mur}/pignon/{g,d}` | 8 × 6 | le triangle sous le toit |
| `toit/{toit}/{0,1}` et `…/neige` | 18,8 × 9,5 | un pan ; le bas de la cellule est l'égout |
| `enseigne/{pain, marteau, pot, botte, chope, anneau}` | 2,2 × 2,2 | posée d'équerre sur la rue |
| `auvent/{0 à 4}` | 6 × 1,7 | la toile des boutiques |
| `lucarne/{g,d}` | 1,6 × 1,7 | |
| `uni` | 2 × 2 | blanc : cheminée, faîte et bord du toit, colorés par les sommets |

`g` est une façade tournée vers la gauche de l'écran, `d` vers la droite.

**Pour y mettre tes propres dessins :** peins par-dessus une cellule, vue de face, à la même place et à la même échelle, puis refais les niveaux plus petits. Rien d'autre ne change.

## Plier une maison

Repère au sol, en mètres : `x` vers le bas-droite de l'écran, `y` vers le bas-gauche, `z` vers le haut.

```
e  = 1.5 × HEX_SIZE / mètres_par_case        unités du monde par mètre : 1,256 pour 43 m
wx = (x − y) × e
wy = −((x + y) / 2 × e) + z × e              l'axe y du monde monte
```

- **Profondeur** d'un sommet : le `wy` du point du sol sous lui, sans la hauteur, puis la règle des arbres, `−wy_sol × 0.0001`.
- **Lumière** : elle vient d'en haut à gauche. Elle est portée par la couleur des sommets, selon l'orientation du mur (`lum` dans `maison.py`).
- **Une bande par étage** : un seul rectangle, coupé au bord des travées, étiré de quelques pour cent.
- **Ne dessine que les faces visibles.** Une maison compte 11 à 13 polygones, soit 21 à 25 triangles.
- **Ordre dans une maison** : garde celui de `maison.py`. À profondeur égale, Bevy garde le dernier dessiné.
- **Ombre** : l'emprise, plus la même décalée vers la droite de l'écran, et l'enveloppe des deux.

## Ranger les maisons d'une case

1. Chaque segment de rue découpe ses deux bords en parcelles, sur deux rangs. Le fond de la case reçoit d'autres places, tournées comme la rue la plus proche.
2. Une parcelle appartient à la case où tombe son centre.
3. Elle disparaît si elle touche une rue, ou une parcelle plus prioritaire, **même si celle-ci est vide**. C'est ce qui garde la règle locale.
4. La case remplit ses parcelles, toujours dans le même ordre, jusqu'à loger ses habitants. S'il en manque, elle ajoute des étages, cinq au plus.

Ce qui a été vérifié sur un quartier d'essai de 31 cases et 213 maisons : les trois règles (locale, stable, sans chevauchement). Les cases logent en moyenne 97 % de leurs habitants, 72 % au pire, dans le centre dense. **Le dessin illustre la population, il ne la calcule pas** : le chiffre vient du serveur.

Changer le tracé d'une rue déplace les maisons de cette rue. C'est voulu.

## Ce que la référence ne montre pas

- Le terrain, les cours, les arbres et la terre battue au pied des murs.
- Les étals devant les boutiques et les chaînes d'angle en pierre, présents sur les planches et laissés de côté pour rester simple.
- Le temps réel : elle a été rendue par un petit moteur Python, pas dans Bevy.
