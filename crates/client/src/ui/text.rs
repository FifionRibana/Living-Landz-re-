//! Every displayed text. A translation is one more function like `fr`.

use shared::goods::Pace;
use shared::people::{Effect, Link, Need, Stat, StressLevel, Why};
use shared::{
    BiomeTypeEnum, BuildingCategoryEnum, BuildingTypeEnum, EquipmentSlotEnum, ItemTypeEnum,
    OrganizationCategory, OrganizationType, ProfessionEnum,
};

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
    UsedUp => "vide",
    Launch => "Lancer",
    Choose => "Choisir",
    Make => "Fabriquer",
    FreeLine => "Ligne libre",
    NoLine => "Ce bâtiment ne fabrique rien.",
    NoRecipe => "Aucune recette connue pour ce bâtiment.",
    FoundHamlet => "Fonder un hameau ici",
    SendHere => "Envoyer ici",
    SendManyHere => "Envoyer ici, {} personnes",
    Grow => "Agrandir",
    GrowTo => "Passer à la taille {}",
    SizeHere => "Taille {} (ici, {} au plus)",
    RoomFor => "Place pour la taille {} sur cette case",
    RoomForBody => "Place pour le corps principal seul, sans cour",
    OnWater => "Ce bâtiment ne se construit pas sur l'eau",
    NoRoomHere => "Pas la place entre les rues de cette case",
    NoShore => "Pas de rive au bon endroit : il sera posé comme un autre bâtiment",
    SmallRoom => "taille {}",
    BodyOnly => "corps seul",
    NoRoom => "pas la place",
    InWater => "sur l'eau",
    BeingBuilt => "En chantier : {}\u{a0}%",
    Demolish => "Détruire",
    ReallyDemolish => "Détruire ce bâtiment ?",
    NoUndo => "On ne peut pas revenir en arrière.",
    StopSite => "Arrêter le chantier",
    ReallyStopSite => "Arrêter ce chantier ?",
    SiteGivesBack => "Ce qui est fini reste. Votre seigneur reprend les matériaux pas encore employés.",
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
    OpenWater => "En pleine eau",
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
    MoveTo => "Déplacer",
    Find => "Le trouver",
    WhereTo => "Touchez la case où aller",
    AndOthers => "et {} de plus",
    Lord => "Seigneur",
    // Works
    Streets => "Rues",
    Extend => "Agrandir",
    Repair => "Réparer",
    Planks => "Planches",
    Stone => "Pierre",
    Metal => "Métal",
    HowToDraw => "Touchez la case de départ, puis celle d'arrivée en tenant Ctrl.",
    Street => "Rue",
    NoStreet => "Aucune rue tracée.",
    Pieces => "Tronçons",
    Length => "Longueur",
    PavingLater => "Ici viendront le choix de la chaussée (terre, empierrée, pavée), la forme de la rue et l'amélioration des rues déjà faites.",
    BuildStreet => "Construire la rue",
    Erase => "Effacer",
    BuildThenNext => "Bâtir, puis case suivante",
    TouchFreeCell => "Touchez une case libre où bâtir.",
    ShapesLater => "Ici viendront la forme des maisons et leur niveau.",
    ExtendLater => "Ici viendront les bâtiments à agrandir, leurs niveaux et ce qu'ils demandent.",
    RepairLater => "Ici viendront les bâtiments abîmés et ce qu'il faut pour les réparer.",
    Fields => "Champs",
    FieldCrops => "Cultures",
    Orchards => "Vergers",
    ChangePlant => "Changer",
    BackToGrass => "Rendre à l'herbe",
    HowToPaint => "Peignez des cases en tenant le bouton de la souris. Repasser dessus les efface.",
    HowToClear => "Peignez les champs à rendre à l'herbe. Ce qui y pousse sera perdu.",
    NearFarm => "Près de la ferme",
    FarFromFarm => "Plus loin : plus de travail",
    RemoteFromFarm => "Très loin : rarement rentable",
    CellIsBuilt => "Case bâtie",
    NothingGrows => "Rien ne pousse ici",
    TooColdForIt => "Trop froid pour cette plante",
    TooHotForIt => "Trop chaud pour cette plante",
    NoFarm => "Pas de ferme",
    NoRoad => "Pas de chemin",
    TooFarFromRoad => "Trop loin du chemin",
    UnderCursor => "Sous le curseur : {}",
    ExpectedHarvest => "Récolte attendue",
    PerPickingWeek => "Par semaine de cueillette",
    WorkAtMost => "Travail, au plus fort",
    HoursAWeek => "{} h par semaine",
    FirstHarvest => "Première moisson",
    Around => "vers le {}",
    PickingMonths => "Cueillette",
    FirstFruits => "Premiers fruits",
    AfterDays => "après {} jours",
    ForAFarmer => "Compté pour un fermier de niveau {}.",
    LayFields => "Tracer les champs",
    FieldOf => "Champ : {}",
    FieldsLater => "Ici viendront les travaux : labour, semis, entretien et moisson.",
    SitesUnderWay => "Chantiers en cours : {}",
    // To do
    NothingToDo => "Rien en cours.",
    TouchToAdd => "Touchez une case pour ajouter une tâche.",
    // Time
    Sunrise => "Lever {}",
    Sunset => "Coucher {}",
    Crops => "Cultures dehors",
    Firewood => "Bois de feu brûlé",
    Roofs => "Usure des toits",
    FoodKeeps => "Garde des vivres",
    Ice => "Récolte de la glace",
    SeasonLater => "Ici viendra ce que la saison change au domaine.",
    InSomeDays => "dans {} jours",
    Day => "Jour",
    Night => "Nuit",
    // Events
    Attacks => "Attaques",
    Trade => "Commerce",
    Buildings => "Bâtiments",
    WeatherAndMist => "Temps et brume",
    Families => "Familles",
    EventsLater => "Ici viendront le tri par sujet et le choix de ce qui prévient.",
    SinceStart => "Depuis l'ouverture du jeu",
    NothingHappened => "Rien pour le moment.",
    AnswersLater => "Ici viendront le détail et les réponses possibles.",
    // Region
    Roads => "Routes",
    Alliances => "Alliances",
    Territory => "Territoire",
    BackToTown => "Revenir au domaine",
    MiddleOfScreen => "Au milieu de l'écran",
    WildLand => "Terres sauvages",
    Population => "Population",
    RoadsLater => "Ici viendront les routes entre domaines : leur état, leur danger, qui les garde.",
    TradeLater => "Ici viendront les convois, leurs trajets et ce qu'ils portent.",
    AlliancesLater => "Ici viendront les alliés, les vassaux et les conflits.",
    TerritoryLater => "Ici viendront les bornes du domaine et les terres à prendre.",
    // People
    Detail => "Détail",
    List => "Liste",
    Needs => "Besoins",
    Training => "Former",
    Name => "Nom",
    Trade_ => "Métier",
    Work => "Travail",
    Place => "Lieu",
    BestAt => "Le meilleur en",
    Tools => "Outils",
    FreeOnes => "Libres",
    Nobody => "Personne ici. Votre seigneur apparaîtra dès que le serveur l'aura envoyé.",
    ItIsYou => "C'est vous",
    StateAndLife => "État et vie",
    Equipment => "Équipement",
    Level => "Niveau",
    Purse => "Bourse",
    Age => "Âge",
    LivesAt => "Loge",
    Mood_ => "Humeur",
    Carries => "Porte",
    Masterwork => "Chef-d'œuvre",
    PutOn => "Choisir un objet",
    TakeOff => "Retirer",
    NothingToWear => "Rien à mettre ici.",
    MadeBy => "par {}",
    WithSomeone => "avec {}",
    RepairedUpTo => "se répare jusqu'à {}",
    PoorState => "{} : état {} sur 100",
    Vigour => "Vigueur",
    Skill => "Adresse",
    Perception => "Perception",
    Mind => "Esprit",
    Will => "Volonté",
    Presence => "Présence",
    WhoLacksWhat => "Qui manque de quoi",
    CannotLearn => "On n'y vient pas depuis : {}.",
    Busy => "Cette personne est occupée.",
    Start => "Commencer",
    ToLive => "Pour vivre",
    EatenDaily => "Consommé chaque jour",
    InAll => "En tout",
    LastsFor => "Tient",
    Satisfaction => "Satisfaction",
    Happiness => "Bonheur",
    ToEat => "Se nourrir",
    ToDrink => "Boire",
    ToDress => "S'habiller",
    ToHouse => "Se loger",
    ToWarm => "Se chauffer",
    ToHeal => "Se soigner",
    ToEnjoy => "Se distraire",
    ToPray => "Prier",
    NeedsOfADomain => "Fondez un domaine pour voir ce qu'il consomme.",
    ToLiveWell => "Pour bien vivre",
    PartsOfFood => "{} parts",
    Drinks => "{} boissons",
    Garments => "{} habits",
    Logs => "{} bûches",
    PeopleAndBeds => "{} gens, {} lits",
    NobodyLacks => "Personne ne manque de rien d'essentiel.",
    BuildAHome => "Bâtir une maison",
    Tiredness => "Fatigue",
    // Why a number is what it is
    GoesTo => "Le bonheur va vers {}",
    DayAtWork => "Un jour de travail change le stress de :",
    DayAtRest => "Un jour de repos change le stress de :",
    OfACraftsman => "100 % : un artisan de niveau 7, reposé",
    QualityComesFrom => "Par rapport à un ouvrage ordinaire (50) :",
    NothingWeighs => "Rien ne pèse dessus.",
    EmptyBelly => "Ventre vide",
    HopeOfSettlers => "Espoir du colon",
    ToolsWeigh => "Outil",
    BareHands => "Sans outil",
    Workshop => "Atelier",
    Pace_ => "Rythme",
    Teaches => "Forme quelqu'un",
    WorkItself => "Travail",
    RestItself => "Repos",
    PlacesNearby => "Taverne, temple ou bains",
    WrathNearby => "Quelqu'un en colère sur la case",
    // How someone is
    YearsOld => "{} ans",
    AtHisBest => "Peut atteindre le niveau {}",
    MakesPossible => "Permet de faire",
    AsksForLevel => "Demande le niveau {}",
    Strongest => "Les plus forts chez vous",
    SimpleGestures => "Gestes de base",
    Experience => "Expérience de la vie",
    WorkSpeed => "Vitesse au travail",
    Traits => "Caractère",
    LifeStory => "Journal de vie",
    Rested => "En forme",
    SoonTired => "Se fatigue",
    MustRest => "Doit se reposer",
    Calm => "Serein",
    Tense => "Tendu : travaille moins vite",
    WornOut => "À bout : peut refuser un ordre",
    InCrisis => "En crise : peut craquer",
    Happy => "Content",
    SoSo => "Mécontent",
    Miserable => "Malheureux : songe à partir",
    Today => "aujourd'hui",
    Arrived => "Arrivée au domaine",
    TookUp => "Prend le métier : {}",
    Masterpiece => "Chef-d'œuvre : {}",
    Broke => "A craqué : {}",
    Healed => "Guérison : {}",
    BornHere => "Naissance au domaine",
    CameOfAge => "Devient adulte",
    CoupleWith => "En couple avec {}",
    HadAChild => "Un enfant : {}",
    Mourned => "Deuil : {}",
    // Families
    AChild => "Enfant",
    DiedAt => "† à {} ans",
    From_ => "de {}",
    FromOneParent => "À la naissance. La zone claire va d'un parent à l'autre.",
    AtTheirBirth => "À la naissance.",
    TiredOnes => "Fatigués",
    StressedOnes => "Stressés",
    // Before an order
    WhoDoesIt => "Qui s'en charge",
    Together => "Ensemble : {}",
    Rushed => "Vite fait",
    NormalPace => "Normal",
    Careful => "Soigné",
    LeastAsked => "Matières",
    AnyQuality => "Toutes",
    LeastStars => "Seulement des matières de {} étoiles au moins",
    ExpectedStars => "{} étoiles",
    From_To => "{} à {}",
    LaunchFor => "Lancer, {}",
    TooLow => "niveau {}, il faut {}",
    MayRefuse => "Peut refuser si on ne le laisse pas souffler : {} %",
    RestsFirst => "Fatigué : se reposera d'abord",
    NotYetKnown => "Le serveur calcule…",
    // Training
    WithMaster => "Avec {}",
    MasterPresence => "Présence {}. Le maître produit moins pendant ce temps.",
    ByPractice => "Par la pratique",
    FromGestures => "Seul, à partir des gestes de base.",
    Apprentice => "Apprenti",
    Companion => "Compagnon",
    MasterOf => "Maître",
    OutOfReach => "hors d'atteinte",
    AMasterIsThere => "Quelqu'un ici peut l'enseigner",
    StartFor => "Commencer, {}",
    // Domain
    Summary => "Résumé",
    Money => "Finances",
    Offices => "Charges",
    Emblem => "Emblème",
    Power => "Pouvoir",
    Hamlet => "Hameau",
    Village => "Village",
    Town => "Bourg",
    City => "Ville",
    HowToFound => "Choisissez votre seigneur, menez-le où vous voulez vivre, puis touchez « Fonder un hameau ici ».",
    Building => "Bâtiment",
    Lines => "Lignes",
    Reserve => "Réserve",
    Upkeep => "Entretien",
    BuildingsSeen => "Tous les bâtiments chargés autour de vous : le serveur ne dit pas encore à qui ils sont.",
    Units => "Unités",
    AtWork => "Au travail",
    Tired => "Fatigués",
    Hurt => "Blessés",
    ToRepair => "À réparer",
    UpkeepAlone => "Vos artisans réparent d'eux-mêmes, entre deux travaux, ce dont l'état passe sous ce seuil.",
    RepairObjects => "Les objets",
    RepairBuildings => "Les bâtiments",
    Never => "Jamais",
    FreeLines => "Lignes libres",
    FullReserves => "Réserves pleines",
    RoomLeft => "{} places libres",
    ToBecome => "Vers le rang de {}",
    Inhabitants => "Habitants",
    NamedUnits => "Unités nommées",
    ConditionsLater => "Ici viendront les conditions pour grandir.",
    Dissolve => "Dissoudre le domaine",
    TheyAreTired => "Il faudrait se reposer",
    TheyRefuse => "L'ordre est refusé",
    WithoutRest => "Tout de suite : ils travailleront sans repos jusqu'à un nouvel ordre.",
    InsistingCosts => "Insister ajoute 5 de stress. Ils travailleront sans repos.",
    AtOnce => "Tout de suite",
    Insist => "Insister",
    RestFirst => "Laisser souffler",
    ReallyDissolve => "Dissoudre ce domaine ?",
    MoneyLater => "Le serveur n'envoie pas encore les comptes.",
    Shrinking => "Ressources qui baissent",
    ShrinkingLater => "Ici viendra ce qui va bientôt manquer.",
    ToDecide => "À décider",
    ToDecideLater => "Ici viendra ce qui attend votre réponse.",
    OfficesLater => "Ici viendront les personnes à qui vous confiez une charge, et ce qui leur est permis.",
    Motto => "Devise",
    EmblemLater => "Ici viendront les formes, les meubles et les couleurs, pour changer d'emblème.",
    Treasury => "Trésor",
    ThisWeek => "Cette semaine",
    TwelveWeeks => "Douze semaines",
    Income => "Recettes",
    Sales => "Ventes",
    MarketTax => "Taxe du marché",
    HearthTax => "Impôt des foyers",
    Tolls => "Péages",
    Spending => "Dépenses",
    Wages => "Salaires",
    BuildingsUpkeep => "Entretien des bâtiments",
    FoodBought => "Vivres achetés",
    Guard => "Garde",
    Deputy => "Adjoint au maire",
    DeputyDoes => "Tout, en votre absence",
    Seneschal => "Sénéchal",
    SeneschalDoes => "Les bâtiments et les chantiers",
    Captain => "Capitaine",
    CaptainDoes => "La garde et les rondes",
    Treasurer => "Argentier",
    TreasurerDoes => "Le trésor et les taxes",
    Butler => "Bouteiller",
    ButlerDoes => "La table, la cave et les fêtes",
    Chamberlain => "Chambellan",
    ChamberlainDoes => "Les unités nommées et leur logement",
    MasterOfApprentices => "Maître des apprentis",
    MasterDoes => "La formation et les apprentis",
    Marshal => "Maréchal",
    MarshalDoes => "Les écuries et les convois",
    Huntsman => "Grand veneur",
    HuntsmanDoes => "Les forêts et la chasse",
    Knight => "Chevalier",
    LocalLord => "Seigneur local",
    OneDomain => "1 domaine",
    Baron => "Baron",
    LandLord => "Seigneur territorial",
    TwoDomains => "2 ou 3 domaines, un bourg",
    Count => "Comte",
    RegionLord => "Seigneur régional",
    FourDomains => "4 domaines dont une ville",
    Duke => "Duc",
    GreatLord => "Seigneur de grande région",
    SevenDomains => "7 domaines, 5 vassaux",
    King => "Roi",
    Sovereign => "Souverain",
    FifteenDomains => "15 domaines, une cité",
    Emperor => "Empereur",
    Supreme => "Suprême",
    ManySovereigns => "Plusieurs souverains sous lui",
    Oaths => "Serments",
    PowerLater => "Ici viendront votre rang, les serments prêtés et reçus.",
    // Production
    Orders => "Ordres",
    Reserves => "Réserves",
    ByPerson => "Par personne",
    WillLack => "Il va manquer",
    WillLackLater => "Ici viendra ce que les ordres en cours vont épuiser.",
    AlwaysKeep => "Toujours garder",
    AlwaysKeepLater => "Ici viendront les réserves à maintenir sans y penser.",
    NewOrder => "Pour un nouvel ordre, touchez un atelier sur la carte, puis « Fabriquer ».",
    NothingCarried => "Personne ne porte rien.",
    ReservesLater => "Pour l'instant, tout est porté par les gens. Les denrées se gardent comme dans le meilleur bâtiment du domaine. Ici viendront les réserves des bâtiments.",
    LostSoon => "Se perd dans les trois jours : {}",
    LostIn => "Se perd dans {}",
    UnderOneDay => "moins d'un jour",
    OverOneYear => "plus d'un an",
    KeepsWell => "sans limite",
    Freshness => "Fraîcheur",
    OutOf100 => "{} sur 100",
    Maker => "Auteur",
    MadeOn => "Date",
    WornBy => "Porté par",
    Faster => "{} % plus rapide",
    Slower => "{} % plus lent",
    MoreUseful => "{} % plus efficace",
    LessUseful => "{} % moins efficace",
    AsOrdinary => "Comme un objet ordinaire",
    NoMoreUse => "Hors d'usage : il ne sert plus",
    PointsToWork => "{} points à la qualité du travail",
    FeedsHalf => "Nourrit moitié moins",
    RoofLeaks => "Un toit prend l'eau",
    RoofsLeak => "{} toits prennent l'eau",
    BuildingClosed => "Un bâtiment est fermé",
    BuildingsClosed => "{} bâtiments sont fermés",
    ObjectWornOut => "Un objet est à bout",
    ObjectsWornOut => "{} objets sont à bout",
    FoodLost => "Des denrées vont se perdre",
    WithinThreeDays => "Dans les trois jours : {}.",
    NameAndState => "{}, état {} sur 100.",
    TheWorst => "Le pire : {}",
    NobodyThere => "On ne peut plus y vivre ni y travailler.",
    LivesWorse => "On y vit et on y travaille moins bien.",
    NeedsCraftsman => "Il faut un artisan libre et des matières.",
    GoThere => "Y aller",
    Later => "Plus tard",
    Matter => "Matière",
    InReserve => "En réserve",
    Weight => "Poids",
    KeepsFor => "Se garde",
    Where => "Porté par",
    // Market
    Goods => "Marchandises",
    PeopleToHire => "Gens à recruter",
    Convoy => "Convoi à commander",
    ConvoyLater => "Ici viendra ce que vous achetez, et son prix.",
    GoodsLater => "Ici viendront les marchandises à vendre dans la région : leur nombre, leur qualité, leur vendeur et leur prix.",
    Recruit => "La recrue",
    RecruitsLater => "Ici viendront les gens qui cherchent un domaine où vivre.",
    RecruitLater => "Ici viendront ce que la personne sait faire et ce qu'elle demande.",
    // Encyclopedia
    Matters => "Matières",
    MatterFamilies => "Familles de matières",
    Objects => "Objets",
    Jobs => "Métiers",
    Organizations => "Organisations",
    World => "Le monde",
    SearchFor => "Chercher…",
    NothingFound => "Rien ne porte ce nom.",
    Land => "Terre",
    BasePrice => "Prix de base",
    UsedFor => "Sert à fabriquer",
    ToBuild => "Sert à bâtir",
    ToMakeSome => "Pour en faire {}, en {}",
    GatheredIn => "Se récolte",
    GathersThere => "Ce qu'on y récolte",
    SomeIn => "× {} en {}",
    FillsNeed => "Répond à un besoin",
    FilledBy => "Ce qui y répond",
    Parts => "{} part",
    FilledTo => "comblé à {}",
    Family => "Famille",
    MatterFamily => "Famille de matières",
    ItsMembers => "En font partie",
    WornAt => "Se porte",
    ForEver => "Sans limite",
    SomeDays => "{} jours",
    SomeHours => "{} heures",
    NotYet => "Pas encore",
    CanBeBuilt => "Peut se bâtir",
    BuildTime => "Durée du chantier",
    Beds => "Lits",
    Brings => "Ce qu'il apporte",
    FallsFaster => "descend {} fois plus vite",
    RestsOn => "Repose sur",
    ThenOn => "Puis sur",
    StartsFrom => "Part du geste",
    SimpleGesture => "Geste de base",
    ASkill => "Compétence",
    SkillFamily => "Famille de compétences",
    MainSkill => "Compétence principale",
    SecondSkill => "Seconde compétence",
    ItsSkills => "Ses compétences",
    CanMake => "Peut fabriquer ou récolter",
    ComesFrom => "On y vient depuis",
    LevelAt => "Niveau {}",
    Neighbours => "Compétences voisines",
    LinkOf => "Lien {}",
    ExpectedThere => "Ce que les gens commencent à y attendre",
    PartOfHappiness => "{} du bonheur",
    ItIsYours => "C'est votre domaine",
    Faithful => "Religion",
    Brotherhood => "Compagnie",
    Statistic => "Statistique",
    Statistics => "Statistiques",
    CountsMost => "Compte le plus",
    CountsToo => "Compte aussi",
    ANeed => "Besoin",
    CountsFor => "Compte dans le bonheur",
    ExpectedFrom => "Attendu dès le rang",
    Heals => "Soigne",
    CuredBy => "Se soigne avec",
    FromToDays => "de {} à {} jours",
    LacksIt => "en manque",
    Affliction => "Affliction",
    Virtue => "Vertu",
    WhatItChanges => "Ce que cela change",
    NothingYet => "Rien encore dans le jeu",
    LevelOfStress => "Niveau de stress",
    GreatRule => "Règle du monde",
    StartsAt => "Commence à",
    FromStress => "à partir de {}",
    ChanceOfRefusal => "Refuse un ordre",
    ToKnowMore => "En savoir plus",
    ItsLevels => "Ses niveaux",
    Soothing => "Ce qui apaise",
    WalksADay => "Fait chaque jour, vers son but",
    MostOnEmptyBelly => "Au plus, le ventre vide",
    LeavesUnder => "On songe à partir sous",
    LeavesAfter => "Un départ est possible après",
    AnHourOfWork => "Une heure de travail",
    AnHourOfRest => "Une heure de repos",
    RestsAt => "On s'arrête à",
    StartsAgainAt => "On reprend à",
    MasterAdds => "Un maître ajoute, au plus",
    SecondSkillAt => "Vitesse, seconde compétence",
    OutsideAt => "Vitesse, hors du métier",
    LeastGifted => "Le moins doué atteint",
    MostGifted => "Le plus doué atteint",
    AYearOfLife => "Une année de vie",
    LosesAPoint => "un point de moins tous les {} ans, après {} ans",
    ComesOfAge => "Adulte",
    FormsACouple => "Couples",
    MotherOf => "Naissances",
    NaturalDeath => "Mort naturelle",
    AtAge => "à {} ans",
    BetweenAges => "de {} à {} ans",
    FromAge => "possible dès {} ans",
    ChildrenOfACouple => "Enfants par couple",
    AtMost => "{} au plus",
    GainsAPoint => "un point de plus à {} ans",
    JustGoodEnough => "Au niveau demandé",
    SoManyAbove => "{} niveaux au-dessus",
    MasterworkFrom => "Chef-d'œuvre possible à partir de",
    SpeedBareHanded => "Vitesse sans outil",
    StillLacks => "Ce qui vous manque",
    CarriedByLord => "porté par votre seigneur",
    NobodyAtLevel => "personne au niveau {}",
    MissingSoMany => "il en manque {}",
    NotBuilt => "pas encore bâti",
    MakesThere => "Ce qu'on y fait",
    InYourDomain => "Dans votre domaine",
    LeadsTo => "Mène à",
    // Messages
    Letters => "Lettres",
    Reports => "Rapports",
    Nearby => "Proximité",
    NoMessage => "Aucun message.",
    MessagesLater => "Ici viendront les lettres des autres joueurs et les rapports de vos gens.",
    LettersLater => "Ici viendront les lettres des autres joueurs, avec leurs propositions d'échange.",
    ReportsLater => "Ici viendront les rapports de vos gens.",
    NearbyLater => "Ici viendra la parole de ceux qui sont près de vous. Le serveur ne la transmet pas encore.",
    // Before the game
    GameName => "Living Landz [re]",
    LogIn => "Connexion",
    FamilyName => "Nom de famille",
    Password => "Mot de passe",
    PasswordAgain => "Confirmer le mot de passe",
    PasswordRules => "Au moins 8 caractères, une majuscule, une minuscule, un chiffre.",
    SignIn => "Se connecter",
    NewAccount => "Créer un compte",
    CreateAccount => "Créer le compte",
    Tests => "Essais",
    FamilyNameNeeded => "Le nom de famille est requis",
    PasswordNeeded => "Le mot de passe est requis",
    PasswordsDiffer => "Les mots de passe ne correspondent pas",
    Character => "Personnage",
    FirstName => "Prénom",
    Look => "Apparence",
    Man => "Homme",
    Woman => "Femme",
    Bust => "Buste",
    Face => "Visage",
    Hair => "Cheveux",
    Clothes => "Habits",
    Random => "Au hasard",
    WearLater => "Ici viendront le couvre-chef, les bijoux et les accessoires.",
    CoatOfArms => "Blason",
    Shield => "Écu",
    Field => "Champ",
    Charge => "Meuble",
    Bordure => "Bordure",
    BordureLater => "Ici viendra la bordure.",
    Validate => "Valider",
    // Pause
    Pause => "Pause",
    Resume => "Reprendre",
    Disconnect => "Se déconnecter",
    // Settings
    FabricTint => "Teinte du tissu",
    TintLater => "Elle mélange les deux couleurs de votre emblème. Le serveur ne les envoie pas encore : rouge et or en attendant.",
    Debug => "Débug",
    ActionSpeed => "Vitesse des actions",
    ActionSpeedNote => "Pour tout le serveur, sur les actions lancées ensuite. Le bouton « Token » d'une action la termine tout de suite.",
    Token => "Token",
    Stop => "Arrêter",
    StopWork => "Ce travail se répète tout seul jusqu'à un nouvel ordre",
    EndNow => "Terminer maintenant (débug)",
    Weather => "Météo",
    WeatherNote => "Le ciel seulement, et sur cet écran seulement : le serveur n'a pas encore de météo.",
    NoWeather => "Aucune",
    Sunny => "Grand soleil",
    Cloudy => "Nuageux",
    Overcast => "Ciel couvert",
    Fog => "Brouillard",
    Drizzle => "Bruine",
    Rain => "Pluie",
    Monsoon => "Mousson",
    Storm => "Orage",
    Hail => "Grêle",
    Snow => "Neige",
    Blizzard => "Blizzard",
    Windy => "Grand vent",
    Gale => "Tempête",
    Language => "Langue",
    French => "Français",
    LanguagesLater => "D'autres langues viendront ici.",
    HoursShown => "Heures affichées",
    LocalTime => "Heure locale",
    ServerTimeLater => "L'heure du serveur viendra ici.",
    Display => "Affichage",
    AlwaysValues => "Toujours afficher les valeurs",
    LikeTheEye => "Comme l'œil du bandeau",
    ReducedHeader => "Bandeau réduit",
    MoreMap => "Plus de carte",
    DarkNightLater => "Ici viendra le choix d'assombrir la carte la nuit.",
    Notifications => "Notifications",
    NotificationsLater => "Ici viendra le choix de ce qui prévient.",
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

pub fn pace(pace: Pace) -> Key {
    match pace {
        Pace::Rushed => Key::Rushed,
        Pace::Normal => Key::NormalPace,
        Pace::Careful => Key::Careful,
    }
}

pub fn why(why: Why) -> Key {
    match why {
        // Named by the server.
        Why::Need(_) | Why::Trait(_) => Key::Unknown,
        Why::EmptyBelly => Key::EmptyBelly,
        Why::Settler => Key::HopeOfSettlers,
        Why::Level => Key::Level,
        Why::Tool => Key::ToolsWeigh,
        Why::BareHands => Key::BareHands,
        Why::Workshop => Key::Workshop,
        Why::Pace => Key::Pace_,
        Why::Material => Key::Materials,
        Why::Teaching => Key::Teaches,
        Why::Mood => Key::Happiness,
        Why::Stress => Key::StressLevel,
        Why::Fatigue => Key::Tiredness,
        Why::Work => Key::WorkItself,
        Why::Rest => Key::RestItself,
        Why::Will => Key::Will,
        Why::Places => Key::PlacesNearby,
        Why::WrathNearby => Key::WrathNearby,
    }
}

pub fn link(link: Link) -> &'static str {
    match link {
        Link::Strong => "fort",
        Link::Medium => "modéré",
        Link::Weak => "faible",
    }
}

pub fn need_icon(need: Need) -> &'static str {
    match need {
        Need::Food => "assiette",
        Need::Drink => "biere",
        Need::Clothing => "etoffe",
        Need::Housing => "maison",
        Need::Warmth => "flamme",
        Need::Care => "sante",
        Need::Leisure => "masque",
        Need::Faith => "priere",
    }
}

pub fn need(need: Need) -> Key {
    match need {
        Need::Food => Key::ToEat,
        Need::Drink => Key::ToDrink,
        Need::Clothing => Key::ToDress,
        Need::Housing => Key::ToHouse,
        Need::Warmth => Key::ToWarm,
        Need::Care => Key::ToHeal,
        Need::Leisure => Key::ToEnjoy,
        Need::Faith => Key::ToPray,
    }
}

/// Icon and name.
pub fn stat(stat: Stat) -> (&'static str, Key) {
    match stat {
        Stat::Vigor => ("marteau", Key::Vigour),
        Stat::Dexterity => ("main", Key::Skill),
        Stat::Perception => ("oeil", Key::Perception),
        Stat::Mind => ("ecole", Key::Mind),
        Stat::Will => ("bouclier", Key::Will),
        Stat::Presence => ("pers", Key::Presence),
    }
}

pub fn stress(level: StressLevel) -> &'static str {
    match level {
        StressLevel::Calm => "Serein",
        StressLevel::Tense => "Tendu",
        StressLevel::Worn => "À bout",
        StressLevel::Crisis => "En crise",
    }
}

/// What a trait changes, with its number.
pub fn effect(effect: Effect, value: f64) -> String {
    let (words, unit) = match effect {
        Effect::Speed => ("Vitesse au travail", "%"),
        Effect::TeamSpeed => ("Vitesse au travail, à plusieurs", "%"),
        Effect::Quality => ("Qualité de l'ouvrage", "points"),
        Effect::Learning => ("Apprentissage", "%"),
        Effect::OutsideLearning => ("Apprentissage hors du métier", "%"),
        Effect::Pupils => ("Apprentissage de ses élèves", "%"),
        Effect::Forgetting => ("Oubli", "%"),
        Effect::Food => ("Nourriture", "%"),
        Effect::Drinks => ("Boissons", "%"),
        Effect::Happiness => ("Bonheur", "points"),
        Effect::VariedTable => ("Bonheur, si la table est variée", "points"),
        Effect::Company => ("Distraction, en travaillant à plusieurs", "%"),
        Effect::Tiring => ("Fatigue au travail", "%"),
        Effect::Recovery => ("Récupération", "%"),
        Effect::RestAlone => ("Récupération, sans personne autour", "%"),
        Effect::RestInCrowd => ("Récupération, dans la foule", "%"),
        Effect::Stress => ("Stress reçu", "%"),
        Effect::StressAway => ("Stress reçu loin du domaine", "%"),
        Effect::StressAround => ("Stress de ceux qui sont sur sa case", "%"),
        Effect::RefusesRest => ("Risque de refuser le repos", "%"),
        Effect::NeverRefuses => return "Ne refuse pas un ordre, même à bout".into(),
    };
    format!("{words} {}\u{a0}{unit}", signed(value.round() as i32))
}

/// With a comma, and without a useless zero: "0,7", "12".
pub fn decimal(n: f64) -> String {
    let words = format!("{n:.1}");
    words.strip_suffix(".0").unwrap_or(&words).replace('.', ",")
}

/// "+4", "−12" or "0".
pub fn signed(n: i32) -> String {
    match n {
        0 => "0".into(),
        n if n > 0 => format!("+{n}"),
        n => format!("−{}", -n),
    }
}

/// A work that waits for its people to be rested.
pub fn rests(work: &str) -> String {
    format!("Repos, puis {work}")
}

/// Chêne, hêtre et charme. Nothing for no name, and no name twice.
pub fn list(names: impl Iterator<Item = String>) -> Option<String> {
    let mut all: Vec<String> = Vec::new();
    for name in names {
        let name = if all.is_empty() { name } else { name.to_lowercase() };
        if !all.iter().any(|n| n.to_lowercase() == name.to_lowercase()) {
            all.push(name);
        }
    }
    let last = all.pop()?;
    Some(if all.is_empty() { last } else { format!("{} et {last}", all.join(", ")) })
}

/// A number at the start of a sentence, in letters when it is small.
pub fn count(n: usize) -> String {
    const WORDS: [&str; 13] = [
        "Zéro", "Un", "Deux", "Trois", "Quatre", "Cinq", "Six", "Sept", "Huit", "Neuf", "Dix", "Onze",
        "Douze",
    ];
    WORDS.get(n).map_or_else(|| n.to_string(), |word| (*word).into())
}

/// With an unbreakable space between thousands: 2 340.
pub fn number(n: impl Into<i64>) -> String {
    let n = n.into();
    let digits = n.unsigned_abs().to_string();
    let mut words = String::from(if n < 0 { "−" } else { "" });
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            words.push('\u{a0}');
        }
        words.push(digit);
    }
    words
}

pub fn month(month: u32) -> &'static str {
    [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ][(month as usize + 11) % 12]
}

/// From 0, the new moon, to 7.
pub fn moon(phase: u32) -> &'static str {
    [
        "Nouvelle lune",
        "Premier croissant",
        "Premier quartier",
        "Lune gibbeuse croissante",
        "Pleine lune",
        "Lune gibbeuse décroissante",
        "Dernier quartier",
        "Dernier croissant",
    ][phase as usize % 8]
}

pub fn organization(kind: OrganizationType) -> &'static str {
    use OrganizationType::*;
    match kind {
        Hamlet => "Hameau",
        Village => "Village",
        Town => "Bourg",
        City => "Ville",
        Barony => "Baronnie",
        County => "Comté",
        Duchy => "Duché",
        Kingdom => "Royaume",
        Empire => "Empire",
        Chapel => "Chapelle",
        Church => "Église",
        Abbey => "Abbaye",
        Diocese => "Diocèse",
        Archdiocese => "Archidiocèse",
        Temple => "Temple",
        Monastery => "Monastère",
        Shop => "Boutique",
        Workshop => "Atelier",
        TradingPost => "Comptoir",
        Market => "Marché",
        MerchantGuild => "Guilde de marchands",
        TradingCompany => "Compagnie de commerce",
        Bank => "Banque",
        Militia => "Milice",
        MercenaryBand => "Bande de mercenaires",
        KnightOrder => "Ordre de chevalerie",
        CraftersGuild => "Guilde d'artisans",
        ScholarsGuild => "Guilde d'érudits",
        ThievesGuild => "Guilde de voleurs",
        Army => "Armée",
        _ => "Organisation",
    }
}

pub fn organization_category(kind: OrganizationCategory) -> Key {
    match kind {
        OrganizationCategory::Territorial => Key::Territory,
        OrganizationCategory::Religious => Key::Faithful,
        OrganizationCategory::Commercial => Key::Trade,
        OrganizationCategory::Social => Key::Brotherhood,
        OrganizationCategory::Unknown => Key::Organizations,
    }
}

pub fn building_category(kind: BuildingCategoryEnum) -> &'static str {
    use BuildingCategoryEnum::*;
    match kind {
        SemiSpecialized => "Atelier à tout faire",
        Metal => "Mine et métal",
        Earth => "Terre et verre",
        Food => "Vivres",
        Wood => "Bois",
        Textile => "Cuir et tissu",
        FineArtisan => "Artisanat fin",
        AnimalBreeding => "Élevage",
        ServiceCombined | ServiceDedicated => "Service",
        Defense => "Défense",
        Infrastructure => "Équipement du domaine",
        Residential => "Maison",
        _ => "Bâtiment",
    }
}

pub fn item_type(id: i16) -> &'static str {
    match ItemTypeEnum::from_id(id) {
        Some(ItemTypeEnum::Resource) => "Matière",
        Some(ItemTypeEnum::Consumable) => "Se consomme",
        Some(ItemTypeEnum::Equipment) => "Équipement",
        Some(ItemTypeEnum::Tool) => "Outil",
        Some(ItemTypeEnum::Weapon) => "Arme",
        Some(ItemTypeEnum::Armor) => "Armure",
        Some(ItemTypeEnum::Accessory) => "Accessoire",
        _ => "",
    }
}

pub fn worn_at(place: EquipmentSlotEnum) -> &'static str {
    use EquipmentSlotEnum::*;
    match place {
        Unknown => "",
        Head => "Tête",
        Chest => "Torse",
        Legs => "Jambes",
        Feet => "Pieds",
        Hands => "Mains",
        MainHand => "Main droite",
        OffHand => "Main gauche",
        Back => "Dos",
        Neck => "Cou",
        Ring1 | Ring2 => "Doigt",
    }
}

/// The glyph of a trade.
pub fn job_icon(job: ProfessionEnum) -> &'static str {
    use ProfessionEnum::*;
    match job {
        Unknown | Settler => "pers",
        Baker => "pain",
        Farmer => "pousse",
        Warrior => "bouclier",
        Blacksmith => "enclume",
        Carpenter => "echelle",
        Miner => "pioche",
        Merchant => "pieces",
        Hunter => "patte",
        Healer => "sante",
        Scholar => "livre",
        Cook => "assiette",
        Fisherman => "ancre",
        Lumberjack => "hache",
        Mason => "maison",
        Brewer => "biere",
        Smelter => "enclume",
        Scout => "bottes",
    }
}

pub const BIOMES: [BiomeTypeEnum; 17] = {
    use BiomeTypeEnum::*;
    [
        Undefined,
        Ocean,
        DeepOcean,
        Desert,
        Savanna,
        Grassland,
        TropicalSeasonalForest,
        TropicalRainForest,
        TropicalDeciduousForest,
        TemperateRainForest,
        Wetland,
        Taiga,
        Tundra,
        Lake,
        ColdDesert,
        Ice,
        River,
    ]
};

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

#[cfg(test)]
mod tests {
    #[test]
    fn species_are_listed_once() {
        let list = |names: &[&str]| super::list(names.iter().map(|name| name.to_string()));
        assert_eq!(list(&[]), None);
        assert_eq!(list(&["Chêne", "Chêne"]).unwrap(), "Chêne");
        assert_eq!(list(&["Chêne", "Hêtre", "Charme"]).unwrap(), "Chêne, hêtre et charme");
    }
}
