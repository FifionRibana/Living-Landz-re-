//! Every displayed text. A translation is one more function like `fr`.

use shared::{BiomeTypeEnum, BuildingTypeEnum};

macro_rules! texts {
    ($($key:ident => $fr:literal,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Key { $($key,)* }

        impl Key {
            pub fn fr(self) -> &'static str {
                match self { $(Key::$key => $fr,)* }
            }
        }
    };
}

texts! {
    // Shown in place of a value the client does not know.
    Unknown => "–",
    // Screens
    Map => "Carte",
    People => "Gens",
    Domain => "Domaine",
    Production => "Production",
    Market => "Marché",
    Encyclopedia => "Encyclopédie",
    Messages => "Messages",
    Settings => "Réglages",
    Region => "Région",
    Works => "Travaux",
    Todo => "À faire",
    Events => "Ce qui se passe",
    // Header
    NoDomain => "Sans domaine",
    FoodDays => "Jours de vivres",
    Coins => "Pièces du trésor",
    Temperature => "Température dehors",
    SeasonAndHour => "Saison et heure",
    ShowValues => "Afficher toutes les valeurs",
    ReduceHeader => "Réduire le bandeau",
    ExpandHeader => "Agrandir le bandeau",
    Winter => "Hiver",
    Spring => "Printemps",
    Summer => "Été",
    Autumn => "Automne",
    // People row
    Everyone => "Tous",
    Free => "Libre",
    SortNear => "Les plus proches d'abord",
    SortFree => "Les plus libres d'abord",
    Tomorrow => "demain",
    InSeconds => "{} s",
    InMinutes => "{} min",
    AtHour => "{} h",
    InDays => "{} j",
    // Sheets
    Close => "Fermer",
    Back => "Retour",
    Enter => "Entrer",
    Leave => "Sortir",
    Altitude => "Altitude",
    Water => "Distance de l'eau",
    Quality => "Qualité",
    State => "État",
    Mood => "Effet sur l'humeur",
    Stress => "Effet sur le stress",
    PeopleHere => "Gens sur la case",
    BuildHere => "Bâtir ici",
    Build => "Bâtir",
    Launch => "Lancer",
    Make => "Fabriquer",
    FreeLine => "Ligne libre",
    NoLine => "Ce bâtiment ne fabrique rien.",
    NoRecipe => "Aucune recette connue pour ce bâtiment.",
    FoundHamlet => "Fonder un hameau ici",
    SendHere => "Envoyer ici",
    SendManyHere => "Envoyer ici, {} personnes",
    Demolish => "Détruire",
    ReallyDemolish => "Détruire ce bâtiment ?",
    NoUndo => "On ne peut pas revenir en arrière.",
    Explore => "Explorer autour",
    Gather => "Récolter : {}",
    NobodyHere => "Envoyez quelqu'un ici pour y travailler.",
    Materials => "Matières",
    NoCost => "Aucune matière demandée.",
    CellNotSeen => "Case pas encore reçue",
    Shoreline => "Littoral",
    Lakebank => "Bord de lac",
    Riverbank => "Rive",
    Inland => "Arrière-pays",
    Every => "Tout",
    Food => "Vivres",
    Homes => "Maisons",
    Animals => "Bêtes",
    Workshops => "Ateliers",
    Services => "Services",
    // Person
    NoTask => "Ne fait rien",
    Health => "Santé",
    Energy => "Énergie",
    StressLevel => "Stress",
    Skills => "Compétences",
    SkillsLater => "Le serveur n'envoie pas encore les compétences.",
    MoveTo => "Déplacer",
    Find => "Le trouver",
    WhereTo => "Touchez la case où aller",
    AndOthers => "et {} de plus",
    Lord => "Seigneur",
}

impl Key {
    /// Put `value` in place of the braces.
    pub fn with(self, value: impl std::fmt::Display) -> String {
        self.fr().replacen("{}", &value.to_string(), 1)
    }
}

impl From<Key> for String {
    fn from(key: Key) -> Self {
        key.fr().to_owned()
    }
}

pub fn biome(biome: BiomeTypeEnum) -> &'static str {
    use BiomeTypeEnum::*;
    match biome {
        Undefined => "Terre inconnue",
        Ocean => "Mer",
        DeepOcean => "Haute mer",
        Desert => "Désert",
        Savanna => "Savane",
        Grassland => "Prairie",
        TropicalSeasonalForest => "Forêt tropicale sèche",
        TropicalRainForest => "Forêt tropicale humide",
        // Ymir's temperate forest: only the name in the code says otherwise.
        TropicalDeciduousForest => "Forêt tempérée",
        TemperateRainForest => "Forêt tempérée humide",
        Wetland => "Marais",
        Taiga => "Taïga",
        Tundra => "Toundra",
        Lake => "Lac",
        ColdDesert => "Désert froid",
        Ice => "Glace",
        River => "Rivière",
    }
}

pub fn building(building: BuildingTypeEnum) -> &'static str {
    use BuildingTypeEnum::*;
    match building {
        AtelierDuFeu => "Atelier du feu",
        AtelierDuBois => "Atelier du bois",
        AtelierTextile => "Atelier textile",
        Mine => "Mine",
        Carriere => "Carrière",
        Charbonniere => "Charbonnière",
        Fonderie => "Fonderie",
        Forge => "Forge",
        SiteExtraction => "Site d'extraction",
        Briqueterie => "Briqueterie",
        AtelierPotier => "Atelier de potier",
        Verrerie => "Verrerie",
        Ferme => "Ferme",
        Moulin => "Moulin",
        Cuisine => "Cuisine",
        Abattoir => "Abattoir",
        Brasserie => "Brasserie",
        QuaiPeche => "Quai de pêche",
        AtelierCharpentier => "Charpenterie",
        Tannerie => "Tannerie",
        AtelierTissage => "Atelier de tissage",
        AtelierArtisanatFin => "Atelier d'artisanat fin",
        Poulailler => "Poulailler",
        Etable => "Étable",
        Bergerie => "Bergerie",
        Porcherie => "Porcherie",
        Ecurie => "Écurie",
        Rucher => "Rucher",
        TempleHospice => "Temple et hospice",
        TaverneComptoir => "Taverne et comptoir",
        EntrepotComptoir => "Entrepôt et comptoir",
        PlaceMarche => "Place du marché",
        LieuDeCulte => "Lieu de culte",
        Hospice => "Hospice",
        BatimentAdmin => "Hôtel de ville",
        Taverne => "Taverne",
        BainsPublics => "Bains publics",
        Theatre => "Théâtre",
        Observatoire => "Observatoire",
        Universite => "Université",
        Palissade => "Palissade",
        TourDeGuet => "Tour de guet",
        MurPierre => "Mur de pierre",
        Murailles => "Murailles",
        DoubleEnceinte => "Double enceinte",
        Entrepot => "Entrepôt",
        GrenierSilo => "Grenier",
        Glaciere => "Glacière",
        Puits => "Puits",
        PontBois => "Pont de bois",
        PontPierre => "Pont de pierre",
        QuaiPort => "Quai du port",
        Aqueducs => "Aqueduc",
        Campement => "Campement",
        HuttePalierI => "Hutte",
        ChaumierePalierI => "Chaumière",
        GrandeChaumiere => "Grande chaumière",
        MaisonSimple => "Maison simple",
        Maison => "Maison",
        GrandeMaison => "Grande maison",
        MaisonDeBourg => "Maison de bourg",
        MaisonBourgeoise => "Maison bourgeoise",
        HotelParticulier => "Hôtel particulier",
        Immeuble => "Immeuble",
        GrandImmeuble => "Grand immeuble",
        ComplexeUrbain => "Complexe urbain",
        Oak => "Chênes",
        Cedar => "Cèdres",
        Larch => "Mélèzes",
    }
}
