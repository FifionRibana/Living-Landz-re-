//! The line around a domain, kept by chunk and told to everyone.

use std::collections::HashSet;

use hexx::HexLayout;
use shared::protocol::{ColorData, TerritoryContourChunkData};
use shared::{ContourSegmentData, TerrainChunkId};

use super::{build_contour, generate_org_colors};
use crate::database::client::DatabaseTables;
use crate::networking::server::bridge::{BridgeEvent, BridgeSender};
use crate::utils::chunks::split_contour_into_chunks;

/// Draws it again from the land of the domain, where it has changed.
pub async fn draw_border(tables: &DatabaseTables, layout: &HexLayout, bridge: &BridgeSender, domain: u64) -> Result<(), String> {
    let land = tables.organizations.load_territory_cells(domain).await?;
    if land.is_empty() {
        return Ok(());
    }
    let land: HashSet<_> = land.iter().map(|cell| cell.to_hex()).collect();
    let mut chunks = split_contour_into_chunks(&build_contour(layout, &land, 0.0, domain));
    // Where it no longer goes, it has to be taken away.
    for chunk in tables.territory_contours.chunks_of(domain).await? {
        chunks.entry(chunk).or_default();
    }
    tables.territory_contours.delete_organization_contours(domain).await?;
    let (border, fill) = generate_org_colors(domain);
    for (TerrainChunkId { x, y }, segments) in chunks {
        if !segments.is_empty() {
            tables.territory_contours.store_contour(domain, x, y, &segments).await?;
        }
        let chunk_id = TerrainChunkId { x, y };
        bridge.send(BridgeEvent::BroadcastTerritoryContourUpdate {
            chunk_id,
            contours: vec![TerritoryContourChunkData {
                organization_id: domain,
                chunk_id,
                segments: segments.iter().map(ContourSegmentData::from_contour_segment).collect(),
                border_color: ColorData::from_array(border),
                fill_color: ColorData::from_array(fill),
            }],
        });
    }
    Ok(())
}
