//! How the game asks for its art in the form it is shipped in.
//!
//! The repository holds the originals, and a build in a checkout draws from
//! them. The website and the desktop packages come with packed art: scenery
//! as WebP, and unit sheets with a palette each (`scripts/pack-world.py` and
//! `scripts/pack-units.py`). Nobody tells a build which of the two it has, so
//! none can be told wrong: [`world_image`] looks which file is there, and a
//! unit sheet says itself how it is packed (`render::sheets`).
//!
//! Browser builds fetch every asset with a hash of its contents in the URL:
//! `assets/sprites/units/citizen_walk_base.png?v=1f0c…`.
//!
//! The game's code and its images must come from the same build: the art
//! manifest is compiled in and says where each frame sits in a sheet. But
//! the code's file name changes with every build while an image's does
//! not, so a browser or a CDN that still holds an older copy of an image
//! would hand it to newer code, which then cuts the sheet in the wrong
//! places (citizens drawn in halves). With the hash in the URL an older
//! copy is never asked for, and an image that has not changed keeps its
//! URL and stays cached.
//!
//! `build.rs` writes the table of hashes. In what order files are fetched is
//! up to [`line`].

/// Only a browser fetches its files.
#[cfg(any(target_arch = "wasm32", test))]
mod ahead;
#[cfg(any(target_arch = "wasm32", test))]
pub mod line;

/// Every file under `assets/` and the hash of its contents, sorted by name.
/// Empty in native builds.
#[cfg(target_arch = "wasm32")]
static ASSET_VERSIONS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/asset_versions.rs"));

/// Resolve a world texture to its shipped format before Bevy chooses
/// a decoder. Where the packed one isn't `there`, it is the original.
fn packed_path(path: String, there: impl Fn(&str) -> bool) -> String {
    if let Some(stem) = path.strip_suffix(".png") {
        let packed = format!("{stem}.webp");
        if there(&packed) {
            return packed;
        }
    }
    path
}

/// The file that holds the world texture the manifest calls `path`. A plain
/// Trunk build only has PNGs.
#[cfg(target_arch = "wasm32")]
pub fn world_image(path: String) -> String {
    packed_path(path, |packed| listed(ASSET_VERSIONS, packed))
}

/// The file that holds the world texture the manifest calls `path`. A
/// package that was unpacked over an older one may have both: the packed one
/// is the newer.
#[cfg(not(target_arch = "wasm32"))]
pub fn world_image(path: String) -> String {
    static PACKAGE: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    let package = PACKAGE.get_or_init(|| {
        let exe = std::env::current_exe().ok()?;
        crate::packaged_asset_dir(&exe)
    });
    match package {
        Some(assets) => packed_path(path, |packed| assets.join(packed).is_file()),
        None => path,
    }
}

/// Whether the browser build has a file of that name.
#[cfg(any(target_arch = "wasm32", test))]
fn listed(versions: &[(&str, &str)], asset: &str) -> bool {
    versions
        .binary_search_by(|(name, _)| (*name).cmp(asset))
        .is_ok()
}

/// `asset` (a path under `assets/`, with forward slashes) as it is fetched:
/// with its version from `versions`, or unchanged if it has none.
#[cfg(any(target_arch = "wasm32", test))]
fn versioned(versions: &[(&str, &str)], asset: &str) -> String {
    match versions.binary_search_by(|(name, _)| (*name).cmp(asset)) {
        Ok(found) => format!("{asset}?v={}", versions[found].1),
        Err(_) => asset.to_owned(),
    }
}

#[cfg(target_arch = "wasm32")]
mod reader {
    use std::path::{Path, PathBuf};

    use bevy::asset::io::wasm::HttpWasmAssetReader;
    use bevy::asset::io::{
        AssetReader, AssetReaderError, AssetSourceBuilder, AssetSourceId, PathStream, Reader,
        VecReader,
    };
    use bevy::asset::AssetApp;
    use bevy::prelude::*;

    use super::{line, versioned, ASSET_VERSIONS};
    use crate::game_state::GameState;

    /// Bevy's HTTP reader, asked for the versioned URL of each asset, and only
    /// when its turn has come.
    struct VersionedReader {
        http: HttpWasmAssetReader,
    }

    impl VersionedReader {
        async fn fetch(&self, asset: &str) -> Result<Vec<u8>, AssetReaderError> {
            let url = PathBuf::from(versioned(ASSET_VERSIONS, asset));
            let mut bytes = Vec::new();
            let mut fetched = self.http.read(&url).await?;
            fetched.read_to_end(&mut bytes).await?;
            Ok(bytes)
        }
    }

    impl AssetReader for VersionedReader {
        async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
            let Some(asset) = path.to_str() else {
                return Err(AssetReaderError::NotFound(path.to_owned()));
            };
            line::turn(asset).await;
            let fetched = self.fetch(asset).await;
            line::settled(asset);
            Ok(VecReader::new(fetched?))
        }

        // The game ships no `.meta` files (`AssetMetaCheck::Never`).
        async fn read_meta<'a>(
            &'a self,
            path: &'a Path,
        ) -> Result<impl Reader + 'a, AssetReaderError> {
            Err::<VecReader, _>(AssetReaderError::NotFound(path.to_owned()))
        }

        async fn read_directory<'a>(
            &'a self,
            path: &'a Path,
        ) -> Result<Box<PathStream>, AssetReaderError> {
            self.http.read_directory(path).await
        }

        async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
            self.http.is_directory(path).await
        }
    }

    /// Make the versioned reader the app's asset source. Call it before the
    /// default plugins are added: the asset plugin keeps a source that is
    /// already registered.
    pub fn register(app: &mut App) {
        app.register_asset_source(
            AssetSourceId::Default,
            AssetSourceBuilder::new(|| {
                Box::new(VersionedReader {
                    http: HttpWasmAssetReader::new("assets"),
                })
            }),
        );
        app.add_systems(OnExit(GameState::MainMenu), line::open);
    }
}

#[cfg(target_arch = "wasm32")]
pub use ahead::{saves_data, AheadPlugin};
#[cfg(target_arch = "wasm32")]
pub use reader::register;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_textures_use_the_shipped_format_and_its_hash() {
        let versions = [("sprites/terrain/sand.webp", "abc")];
        let path = "sprites/terrain/sand.png";
        let there = |packed: &str| listed(&versions, packed);
        assert_eq!(packed_path(path.into(), |_| false), path);
        let packed = packed_path(path.into(), there);
        assert_eq!(
            versioned(&versions, &packed),
            "sprites/terrain/sand.webp?v=abc"
        );
        assert_eq!(packed_path("fish.png".into(), there), "fish.png");
        // A build in a checkout has the originals.
        assert_eq!(world_image(path.into()), path);
    }

    #[test]
    fn an_asset_is_fetched_with_its_version() {
        let versions = [
            ("data/art.roe", "00000000000000aa"),
            ("sprites/units/citizen_walk_base.png", "1f0c000000000000"),
            ("sprites/units/citizen_walk_team.png", "2e0d000000000000"),
        ];
        assert_eq!(
            versioned(&versions, "sprites/units/citizen_walk_base.png"),
            "sprites/units/citizen_walk_base.png?v=1f0c000000000000"
        );
        assert_eq!(
            versioned(&versions, "data/art.roe"),
            "data/art.roe?v=00000000000000aa"
        );
        // A file the build did not see is asked for as it is.
        assert_eq!(
            versioned(&versions, "sprites/units/new.png"),
            "sprites/units/new.png"
        );
        assert_eq!(versioned(&[], "fonts/Cinzel.ttf"), "fonts/Cinzel.ttf");
    }
}
