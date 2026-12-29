// Living Landz : rivières, côtes, lacs, falaises, dunes, sel, et accord des sprites au sol.
//
// Règles communes
//  - Toutes les longueurs sont en METRES, dans le plan de la carte (x à droite, y vers le bas).
//  - Chaque fonction rend une COUCHE : couleur linéaire prémultipliée + alpha. Elle ne lit pas le sol,
//    elle se pose dessus. On empile avec sur(dessous, dessus) ou avec le mélange du GPU.
//  - Aucune texture requise : seulement une distance, et l'abscisse le long du tracé.

// ---------------------------------------------------------------- bruit (le même que terrain_signed_sdf_painterly)
fn hash21(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}
fn noise2d(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash21(i), hash21(i + vec2(1.0, 0.0)), u.x),
               mix(hash21(i + vec2(0.0, 1.0)), hash21(i + vec2(1.0, 1.0)), u.x), u.y);
}
/// Bruit centré, d'écart type proche de 1. `taille` : grosseur des taches, en mètres.
fn br(p: vec2<f32>, taille: f32, graine: f32) -> f32 {
    let q = p / (taille * 2.4) + vec2(graine * 17.13, graine * 9.71);
    let r = vec2(0.8 * q.x - 0.6 * q.y, 0.6 * q.x + 0.8 * q.y) * 2.03 + 31.7;
    return (noise2d(q) + 0.5 * noise2d(r) - 0.75) * 3.6;
}
fn cloche(x: f32) -> f32 { return exp(-x * x); }

// ---------------------------------------------------------------- couches
fn lin(r: f32, v: f32, b: f32) -> vec3<f32> { return pow(vec3(r, v, b) / 255.0, vec3(2.2)); }
fn couche(c: vec3<f32>, a: f32) -> vec4<f32> { let k = saturate(a); return vec4(c * k, k); }
fn sur(dessous: vec4<f32>, dessus: vec4<f32>) -> vec4<f32> { return dessus + dessous * (1.0 - dessus.a); }
/// Dernière étape d'un Material2d en AlphaMode2d::Blend, qui attend une couleur NON prémultipliée.
fn sortie(c: vec4<f32>) -> vec4<f32> { return vec4(c.rgb / max(c.a, 0.0001), c.a); }

// ---------------------------------------------------------------- RIVIERE
struct Riviere {
    s: f32,        // abscisse le long du tracé, vers l'aval
    d: f32,        // distance signée à l'axe : positive sur la rive droite
    demi: f32,     // demi-largeur de l'eau
    courbure: f32, // -1..1 : positive quand la rivière tourne vers la droite
    rapide: f32,   // 0 plaine, 1 torrent : vient de la pente
}
struct Trace { r: f32, hors: f32, ext: f32 }

fn trace(p: vec2<f32>, v: Riviere) -> Trace {
    let d = v.d + br(p, 3.5, 1.0) * 0.7 + br(p, 0.9, 2.0) * 0.2;
    let r = d / v.demi;
    // ext > 0 : rive creusée (extérieur du virage). ext < 0 : banc de gravier (intérieur).
    return Trace(r, (abs(r) - 1.0) * v.demi, clamp(-v.courbure * sign(r), -1.0, 1.0));
}

/// Passe 1, dans le sol : herbe humide, gravier dedans, talus dehors, liseré de vase.
fn riviere_berge(p: vec2<f32>, v: Riviere) -> vec4<f32> {
    let t = trace(p, v);
    let banc = saturate(-t.ext * 1.6 - 0.1);
    let largeur = 1.2 + 8.0 * banc;
    var c = couche(lin(60.0, 74.0, 52.0), saturate(1.0 - t.hors / 10.0) * 0.16);
    let grav = lin(168.0, 156.0, 134.0) * (1.0 + br(p, 0.45, 3.0) * 0.10);
    c = sur(c, couche(grav, saturate(1.1 - t.hors / largeur + br(p, 1.0, 4.0) * 0.22) * saturate(0.25 + banc) * 0.9));
    c = sur(c, couche(lin(106.0, 92.0, 70.0), saturate(1.15 - t.hors / 1.1 + br(p, 0.7, 5.0) * 0.25) * 0.65));
    let talus = saturate(t.ext * 1.6) * saturate(1.0 - abs(t.hors - 0.4) / 0.9);
    return sur(c, couche(lin(78.0, 64.0, 48.0), talus * 0.75));
}

/// Filets étirés le long du courant. Deux phases fondues : le motif avance sans jamais s'étirer.
fn filets(s: f32, d: f32, temps: f32, vitesse: f32) -> f32 {
    let q = vec2(s / 4.6, d * 1.7);
    let a = fract(temps * 0.25);
    let b = fract(temps * 0.25 + 0.5);
    let pas = vitesse * 4.0 / 4.6;
    let na = noise2d(q - vec2(a * pas, 0.0)) + 0.5 * noise2d(q * 2.1 - vec2(a * pas * 2.1, 9.0));
    let nb = noise2d(q + 43.0 - vec2(b * pas, 0.0)) + 0.5 * noise2d(q * 2.1 + 71.0 - vec2(b * pas * 2.1, 9.0));
    return (mix(na, nb, abs(2.0 * a - 1.0)) - 0.75) * 4.2;
}

/// Passe 2, par-dessus : plus profonde vers la rive creusée, filets, écume seulement si ça descend vite.
fn riviere_eau(p: vec2<f32>, v: Riviere, temps: f32, claire: vec3<f32>, profonde: vec3<f32>) -> vec4<f32> {
    let t = trace(p, v);
    let prof = clamp((1.0 - t.r * t.r) * (1.0 + 0.8 * t.ext * abs(t.r)), 0.0, 1.3);
    let f = filets(v.s, v.d, temps, mix(0.8, 2.6, v.rapide));
    var c = mix(claire, profonde, saturate(pow(prof, 0.7)));
    c *= 1.0 + f * saturate(prof * 1.4) * 0.07;
    let crete = saturate(f * 1.1 - 1.5) * saturate(prof * 1.6);
    c = mix(c, lin(170.0, 190.0, 196.0), crete * (0.4 + 0.5 * v.rapide));
    return couche(c, 0.4 - t.hors * 0.8);
}

// ---------------------------------------------------------------- COTE
/// Passe 1, dans le sol. `sd` : distance à la côte, positive dans l'eau.
/// `largeur` : de 0 (pente raide, pas de plage) à 25 m (baie plate). `sable` : couleur de la région.
fn plage(p: vec2<f32>, sd: f32, largeur: f32, sable: vec3<f32>) -> vec4<f32> {
    let la = max(largeur, 0.1);
    let t = (-sd + br(p, 5.0, 11.0) * 1.1 + br(p, 1.3, 12.0) * 0.45) / la;
    let present = smoothstep(0.5, 3.0, largeur);
    let sec = sable * (1.0 + br(p, 0.5, 13.0) * 0.045 + br(p, 4.0, 14.0) * 0.05);
    var c = couche(sec, (1.0 - saturate((t - 0.72) * 2.6 + br(p, 1.1, 15.0) * 0.32)) * present);
    c = sur(c, couche(sable * 0.62, saturate((0.36 - t) * 5.0 + br(p, 2.0, 16.0) * 0.18) * 0.8 * present));
    // laisse de mer : algues déposées par la marée haute
    let laisse = cloche((t - 0.42 + br(p, 2.4, 17.0) * 0.05) / 0.035) * saturate(br(p, 0.8, 18.0) * 0.8 + 0.3);
    return sur(c, couche(lin(96.0, 92.0, 70.0), laisse * 0.6 * present));
}

struct TonsMer { haut_fond: vec3<f32>, moyen: vec3<f32>, large: vec3<f32> }

/// Passe 2 : la mer. Trois lignes d'écume qui avancent vers la plage.
fn mer(p: vec2<f32>, sd: f32, temps: f32, tons: TonsMer, ecume: f32) -> vec4<f32> {
    let pr = pow(saturate(sd / 36.0), 0.7);
    var c = mix(tons.haut_fond, tons.moyen, saturate(pr * 1.9));
    c = mix(c, tons.large, saturate(pr * 2.0 - 1.0));
    c *= 1.0 + br(p, 5.0, 21.0) * 0.05;
    var m = couche(c, (sd + br(p, 3.0, 22.0) * 0.5) / 2.2 + 0.35);
    for (var i = 0; i < 3; i++) {
        let k = f32(i);
        let phase = fract(temps * 0.06 + k / 3.0);
        let o = mix(15.0, 0.8, phase);                       // du large vers le sable
        let ep = mix(0.9, 0.5, phase);
        let force = smoothstep(0.0, 0.35, phase) * (1.0 - smoothstep(0.92, 1.0, phase)) * mix(0.25, 0.85, phase);
        let e = cloche((sd - o - br(p, 4.0, 23.0) * 0.8 - br(p, 1.1, 24.0) * 0.25) / ep)
              * saturate(br(p, 3.4, 25.0 + k) * 0.8 + 0.65);
        m = sur(m, couche(lin(214.0, 224.0, 228.0), e * force * ecume));
    }
    return m;
}

// ---------------------------------------------------------------- LAC
/// Passe 1. `sd` positive sur la terre. `douceur` 0..1 : 1 quand la rive est plate.
fn berge_lac(p: vec2<f32>, sd: f32, douceur: f32) -> vec4<f32> {
    let d = sd + br(p, 5.0, 31.0) * 1.3 + br(p, 1.2, 32.0) * 0.3;
    var c = couche(lin(60.0, 74.0, 52.0), saturate(1.0 - d / 14.0) * 0.14);
    let vase = lin(152.0, 142.0, 118.0) * (1.0 + br(p, 0.7, 33.0) * 0.06);
    c = sur(c, couche(vase, saturate(1.15 - d / (1.4 + 9.0 * douceur) + br(p, 1.0, 34.0) * 0.25) * 0.8));
    return sur(c, couche(lin(112.0, 102.0, 82.0), saturate(1.1 - d / 1.3 + br(p, 0.8, 35.0) * 0.2) * 0.7));
}
/// Passe 2.
fn eau_lac(p: vec2<f32>, sd: f32, temps: f32) -> vec4<f32> {
    let d = sd + br(p, 5.0, 31.0) * 1.3 + br(p, 1.2, 32.0) * 0.3;
    let pr = saturate(-d / 16.0);
    var c = mix(lin(126.0, 138.0, 122.0), lin(76.0, 98.0, 110.0), pow(pr, 0.6)) * (1.0 + br(p, 6.0, 36.0) * 0.05);
    let ride = saturate(sin(p.y * 2.9 + p.x * 0.18 + br(p, 5.0, 37.0) * 2.2 + temps * 0.5) * 4.0 - 3.1);
    c = mix(c, lin(138.0, 160.0, 170.0), ride * pr * saturate(br(p * vec2(0.3, 1.0), 2.0, 38.0) * 0.8) * 0.42);
    return couche(c, 0.42 - d * 0.75);
}

// ---------------------------------------------------------------- FALAISE
struct Falaise {
    s: f32,       // abscisse le long de la lèvre
    d: f32,       // distance à la lèvre, positive vers le bas de la pente
    h: f32,       // hauteur de la chute, en mètres ; 0 aux deux bouts
    eboulis: f32, // 1 : pierres au pied. 0 : la paroi tombe dans l'eau.
    face: f32,    // 1 : tournée vers le bas de l'écran. 0 : de profil. -1 : de dos.
}
const STRATES: u32 = 0u;   // calcaire, grès, craie, latérite, argile
const COLONNES: u32 = 1u;  // basalte
const MASSIF: u32 = 2u;    // granite, gneiss

fn paroi_base(p: vec2<f32>, teinte: vec3<f32>) -> vec3<f32> {
    let large = br(p, 20.0, 41.0);
    let moyen = br(p, 8.0, 42.0);
    var c = teinte * (0.90 - 0.16 * large);
    c *= 1.0 - 0.22 * smoothstep(0.3, 1.4, moyen);
    return c * (1.0 + 0.06 * br(p, 1.2, 43.0));
}

/// Eboulis, paroi, herbe qui retombe. Les vires sont transparentes : on y voit le sol du biome.
/// `minerai.a` : 0 = aucun. `couche_min` : vrai pour une couche horizontale, faux pour des coulures.
fn falaise(p: vec2<f32>, v: Falaise, genre: u32, teinte: vec3<f32>, epaisseur: f32,
           minerai: vec4<f32>, couche_min: bool) -> vec4<f32> {
    let bout = saturate(v.h / 4.0);
    let co = br(p, 7.0, 51.0) * min(v.h, 18.0) * 0.09 + br(p, 2.6, 52.0) * 0.5 + br(p, 0.9, 53.0) * 0.2;
    let d = v.d + co;
    let larg = v.h * (0.12 + 0.78 * saturate(v.face)) + 0.01;
    let t = d / larg;                    // 0 à la lèvre, 1 au pied
    let z = (1.0 - t) * v.h;             // altitude au-dessus du pied
    let pied = d - larg;
    let base = paroi_base(p, teinte);

    // le sol autour
    var c = couche(lin(40.0, 38.0, 30.0), exp(-max(pied, 0.0) / 3.2) * step(-1.0, pied) * 0.34 * bout * v.eboulis);
    let e = saturate((exp(-max(pied, 0.0) / 3.6) * 1.35 - 0.5 + br(p, 1.5, 54.0) * 0.2 + br(p, 0.45, 55.0) * 0.22) * 2.0)
          * saturate(exp(-max(pied, 0.0) / 5.0) * 1.7) * step(-2.0, pied);
    c = sur(c, couche(base * 0.80, e * 0.72 * bout * v.eboulis));
    c = sur(c, couche(base, exp(min(d, 0.0) / 2.0) * saturate(0.35 + br(p, 1.2, 56.0) * 0.4) * step(d, 1.0) * 0.6 * bout));

    // la paroi : relief lu dans le bruit de la lèvre, éclairé d'en haut à gauche
    let co2 = br(p + vec2(0.8, 0.0), 7.0, 51.0) * min(v.h, 18.0) * 0.09 + br(p + vec2(0.8, 0.0), 2.6, 52.0) * 0.5;
    let co1 = br(p - vec2(0.8, 0.0), 7.0, 51.0) * min(v.h, 18.0) * 0.09 + br(p - vec2(0.8, 0.0), 2.6, 52.0) * 0.5;
    var r = base * (1.0 + clamp((co1 - co2) * 0.95, -0.46, 0.40));
    var vire = 0.0;
    if (genre == STRATES) {
        let q = z / epaisseur + br(p, 11.0, 57.0) * 0.5 + br(p, 3.0, 58.0) * 0.13;
        let i = floor(q);
        let f = q - i;
        let h1 = hash21(vec2(i, 1.7));
        let h2 = hash21(vec2(i, 5.3));
        let clair = saturate((f - 0.72) / 0.2) * (0.4 + 0.6 * h1);
        let creux = saturate((0.24 - f) / 0.2) * (0.35 + 0.65 * h2) * clamp(0.65 + br(p, 3.4, 59.0) * 1.2, 0.0, 1.2);
        r *= 0.90 + 0.22 * h1 + 0.16 * clair - 0.48 * creux;
        // joints verticaux, décalés d'une couche à l'autre
        let jw = (1.6 + 2.6 * h2) * epaisseur;
        let u = v.s / jw + h1 * 9.0 + br(p, 2.0, 60.0) * 0.12;
        let joint = saturate(1.0 - abs(u - round(u)) * jw / 0.22) * step(0.42, hash21(vec2(round(u), i)));
        r *= 1.0 - 0.32 * joint * saturate(br(p, 3.0, 61.0) * 1.4 + 0.6);
        vire = step(0.45, h2) * saturate((f - 0.45) / 0.3) * saturate(br(p, 3.6, 62.0) * 3.0 - 0.9 + h1 * 0.5);
    } else if (genre == COLONNES) {
        let u = v.s / 1.35 + br(p, 9.0, 57.0) * 0.6;
        let i = floor(u);
        let f = u - i;
        let h1 = hash21(vec2(i, 2.1));
        r *= (0.74 + 0.48 * h1) * (1.22 - 0.5 * f) - 0.5 * saturate(1.0 - min(f, 1.0 - f) * 1.35 / 0.2);
        let q = z / (1.9 + 2.2 * hash21(vec2(i, 7.9))) + h1 * 3.0;
        r *= 1.0 - 0.25 * saturate((0.14 - fract(q)) / 0.1);
    } else {
        let a = br(p, 5.0, 57.0);
        let b = br(p, 1.9, 58.0);
        r *= 1.0 - saturate(1.0 - abs(a) * 9.0) * 0.38 - saturate(1.0 - abs(b) * 7.0) * 0.2;
        vire = saturate(br(p, 3.0, 62.0) * 2.4 - 1.5);
    }
    r *= 1.10 - 0.55 * smoothstep(0.30, 1.0, t);
    r = mix(r, lin(142.0, 146.0, 120.0), saturate(br(p, 2.2, 63.0) * 1.8 - 0.3) * 0.2);     // lichen
    if (minerai.a > 0.0) {
        let coulure = saturate(br(vec2(v.s, 0.0), 1.6, 64.0) * 1.2 - 0.4 + br(p, 1.5, 65.0) * 0.35) * smoothstep(0.08, 0.25, t) * (1.3 - t);
        let bande = 1.0 - smoothstep(0.10, 0.14, abs(z / max(v.h, 0.1) - 0.5 + br(p, 9.0, 66.0) * 0.08));
        r = mix(r, minerai.rgb * (0.35 + 0.65 * r.g / max(teinte.g, 0.01)), select(coulure, bande, couche_min) * minerai.a);
    }
    let dans = saturate(d / 0.35 + 0.5) * saturate((larg - d) / 0.5 + 0.5) * bout;
    // l'herbe retombe sur la lèvre : on laisse simplement voir le sol
    let feston = saturate((br(p, 0.55, 67.0) * 1.1 + br(p, 2.2, 68.0) * 0.9 + 0.1 - d) / 0.35) * step(-0.6, d);
    return sur(c, couche(r, dans * (1.0 - 0.85 * vire) * (1.0 - 0.9 * feston)));
}

// ---------------------------------------------------------------- DUNES ET SEL (multiplier la couleur du sol)
/// Pente douce au vent, pente raide à l'abri, arête claire. `longueur` : 30 m environ.
fn dune(p: vec2<f32>, longueur: f32) -> f32 {
    let t = (p.y * 1.7 + p.x * 0.42) / longueur + br(p, 24.0, 71.0) * 0.55 + br(p, 9.0, 72.0) * 0.12;
    let f = fract(t);
    let force = clamp(0.75 + br(p, 20.0, 73.0) * 0.35, 0.15, 1.2);
    let face = smoothstep(0.70, 0.74, f) * (1.0 - smoothstep(0.88, 1.0, f)) * saturate(force * 1.3 - 0.2);
    let arete = cloche((f - 0.70) / 0.035) * saturate(force * 1.3 - 0.2);
    return 1.0 + 0.18 * (f / 0.72) * step(f, 0.72) * force - 0.42 * face + 0.22 * arete;
}
/// Croûte de sel : plaques polygonales, bourrelets clairs. `cote` : 1 au coeur, 0 au bord du lac disparu.
fn croute_sel(p: vec2<f32>, cote: f32) -> vec4<f32> {
    let q = p / 5.5 + vec2(br(p, 6.0, 81.0), br(p, 6.0, 82.0)) * 0.12;
    let i = floor(q);
    var d1 = 9.0;
    var d2 = 9.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = i + vec2(f32(x), f32(y));
            let o = c + 0.15 + 0.7 * vec2(hash21(c), hash21(c + 47.0));
            let d = distance(q, o);
            if (d < d1) { d2 = d1; d1 = d; } else if (d < d2) { d2 = d; }
        }
    }
    let bord = d2 - d1;
    var c = lin(222.0, 215.0, 203.0) * (1.0 + br(p, 9.0, 83.0) * 0.04 + br(p, 0.7, 84.0) * 0.025);
    c *= 1.0 - 0.16 * (1.0 - smoothstep(0.03, 0.09, bord));
    c = mix(c, lin(240.0, 236.0, 228.0), cloche((bord - 0.13) / 0.05) * 0.7);
    return couche(c, (cote - 0.18 + br(p, 4.0, 85.0) * 0.10) * 4.0);
}

// ---------------------------------------------------------------- ACCORD (arbres, bâtiments, bêtes, bateaux)
fn vers_oklab(c: vec3<f32>) -> vec3<f32> {
    let m = vec3(dot(c, vec3(0.4122214708, 0.5363325363, 0.0514459929)),
                 dot(c, vec3(0.2119034982, 0.6806995451, 0.1073969566)),
                 dot(c, vec3(0.0883024619, 0.2817188376, 0.6299787005)));
    let l = pow(max(m, vec3(0.0)), vec3(1.0 / 3.0));
    return vec3(dot(l, vec3(0.2104542553, 0.7936177850, -0.0040720468)),
                dot(l, vec3(1.9779984951, -2.4285922050, 0.4505937099)),
                dot(l, vec3(0.0259040371, 0.7827717662, -0.8086757660)));
}
fn depuis_oklab(c: vec3<f32>) -> vec3<f32> {
    let l = vec3(c.x + 0.3963377774 * c.y + 0.2158037573 * c.z,
                 c.x - 0.1055613458 * c.y - 0.0638541728 * c.z,
                 c.x - 0.0894841775 * c.y - 1.2914855480 * c.z);
    let m = l * l * l;
    return max(vec3(dot(m, vec3(4.0767416621, -3.3077115913, 0.2309699292)),
                    dot(m, vec3(-1.2684380046, 2.6097574011, -0.3413193965)),
                    dot(m, vec3(-0.0041960863, -0.7034186147, 1.7076147010))), vec3(0.0));
}
/// `c` : couleur linéaire du sprite. `sol` : couleur linéaire du sol sous lui (biome, sans détail).
/// `teinte` : 0.38 pour les arbres, 0.20 pour les bâtiments. `vif_max` : 0.078.
fn accorder(c: vec3<f32>, sol: vec3<f32>, p: vec2<f32>, teinte: f32, vif_max: f32) -> vec3<f32> {
    var o = vers_oklab(c);
    let g = vers_oklab(sol);
    let seuil = g.x * 0.66;
    o.x += max(seuil - o.x, 0.0) * 0.42;                 // le trait noir devient brun
    o.x = mix(o.x, g.x, 0.13);
    let vif = length(o.yz) + 1e-5;
    let ab = mix(o.yz * (vif_max * tanh(vif / vif_max) / vif), g.yz, teinte);
    o.x += br(p, 0.5, 91.0) * 0.012 + br(p, 2.2, 92.0) * 0.016;  // grain de peinture
    return depuis_oklab(vec3(o.x, ab));
}
