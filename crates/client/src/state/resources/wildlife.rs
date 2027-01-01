use bevy::prelude::*;
use shared::protocol::messages::WildlifeMsg;

/// The wild animals in sight and the tracks, as the server last told.
#[derive(Resource, Default)]
pub struct Wildlife(pub WildlifeMsg);
