use bevy::prelude::*;
use shared::protocol::messages::WildlifeMsg;
use shared::wildlife::FlockView;

/// The wild animals in sight and the tracks, as the server last told.
#[derive(Resource, Default)]
pub struct Wildlife(pub WildlifeMsg);

/// The flocks of the domain, and who last came for them.
#[derive(Resource, Default)]
pub struct Flocks(pub Vec<FlockView>);
