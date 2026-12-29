//! Every displayed text. A translation is one more function like `fr`.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Map,
    People,
    Domain,
    Production,
    Market,
    Encyclopedia,
    Messages,
    Settings,
    Region,
    Works,
    Todo,
    /// Shown in place of a value the client does not know.
    Unknown,
}

impl Key {
    pub fn fr(self) -> &'static str {
        match self {
            Key::Map => "Carte",
            Key::People => "Gens",
            Key::Domain => "Domaine",
            Key::Production => "Production",
            Key::Market => "Marché",
            Key::Encyclopedia => "Encyclopédie",
            Key::Messages => "Messages",
            Key::Settings => "Réglages",
            Key::Region => "Région",
            Key::Works => "Travaux",
            Key::Todo => "À faire",
            Key::Unknown => "–",
        }
    }
}

impl From<Key> for String {
    fn from(key: Key) -> Self {
        key.fr().to_owned()
    }
}
