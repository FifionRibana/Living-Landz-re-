// =============================================================================
// STATES - Application state machine
// =============================================================================
//
// Hierarchy:
//
// AppState (top-level)
// ├── Login
// │   └── AuthScreen (SubState)
// │       ├── Login (default)
// │       └── Register
// ├── CharacterCreation
// ├── CoatOfArmsCreation
// └── InGame
//     ├── GameView (SubState) ← what fills the window
//     │   ├── Map (default)
//     │   ├── Cell (the scene inside a cell)
//     │   └── People, Domain, Production, Market, Encyclopedia, Messages, Settings
//     │
//     └── Overlay (SubState) ← opened on top of it
//         ├── None (default)
//         ├── Region, Works, Todo, Time, Events
//         └── PauseMenu

use bevy::prelude::*;

/// Top-level application state
#[derive(States, Default, Debug, Clone, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    Login,
    CharacterCreation,
    CoatOfArmsCreation,
    InGame,
}

/// Authentication sub-screen — only exists when AppState::Login
#[derive(SubStates, Default, Debug, Clone, PartialEq, Eq, Hash)]
#[source(AppState = AppState::Login)]
pub enum AuthScreen {
    #[default]
    Login,
    Register,
}

/// Main game view, only exists when AppState::InGame. Every other view covers the map.
#[derive(SubStates, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[source(AppState = AppState::InGame)]
pub enum GameView {
    #[default]
    Map,
    Cell,
    People,
    Domain,
    Production,
    Market,
    Encyclopedia,
    Messages,
    Settings,
}

impl GameView {
    /// Reachable by the keys 1 to 7, in this order.
    pub const SCREENS: [Self; 7] = [
        Self::Map,
        Self::People,
        Self::Domain,
        Self::Production,
        Self::Market,
        Self::Encyclopedia,
        Self::Messages,
    ];
}

/// Opened on top of the current view, only in InGame.
#[derive(SubStates, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[source(AppState = AppState::InGame)]
pub enum Overlay {
    #[default]
    None,
    PauseMenu,
    Region,
    Works,
    Todo,
    Time,
    Events,
}
