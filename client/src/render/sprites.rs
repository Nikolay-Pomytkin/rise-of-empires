//! Sprite asset loading.
//!
//! Native and WASM both load through Bevy's asset server. Trunk copies
//! `client/assets` next to the page so the browser fetches them over HTTP.

use bevy::prelude::*;

/// Loaded sprite assets.
#[derive(Resource, Default)]
pub struct SpriteAssets {
    pub town_center: Option<Handle<Image>>,
    pub barracks: Option<Handle<Image>>,
    pub villager: Option<Handle<Image>>,
    pub soldier: Option<Handle<Image>>,
    pub tree: Option<Handle<Image>>,
    pub gold_mine: Option<Handle<Image>>,
    pub stone_quarry: Option<Handle<Image>>,
    pub berry_bush: Option<Handle<Image>>,
}

pub fn load_sprite_assets(mut commands: Commands, asset_server: Res<AssetServer>) {
    info!("Loading sprite assets");
    commands.insert_resource(SpriteAssets {
        town_center: Some(asset_server.load("sprites/buildings/town_center.png")),
        barracks: Some(asset_server.load("sprites/buildings/barracks.png")),
        villager: Some(asset_server.load("sprites/units/villager.png")),
        soldier: Some(asset_server.load("sprites/units/soldier_idle.png")),
        tree: Some(asset_server.load("sprites/resources/tree.png")),
        gold_mine: Some(asset_server.load("sprites/resources/gold_mine.png")),
        stone_quarry: Some(asset_server.load("sprites/resources/stone_quarry.png")),
        berry_bush: Some(asset_server.load("sprites/resources/berry_bush.png")),
    });
}
