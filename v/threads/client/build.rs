//! Browser builds only: write a table of every asset and a hash of its
//! contents, which `src/shipped_assets.rs` puts in each asset's URL.
//!
//! `menu/{scene}-1440.webp` and `menu/{scene}-2160.webp` stay on disk for
//! native packages. The browser always loads the 1080p painting, so those
//! two are left out of this table. `scripts/build-site.sh` deletes the same
//! files from the production site after Trunk copies `assets/`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let mut table = String::from("&[\n");
    // Native builds read assets from disk and have nothing to keep in step,
    // so they also need no rebuild when an asset changes.
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        println!("cargo:rerun-if-changed=assets");
        println!("cargo:rerun-if-env-changed=ROE_WEB_SPRITES");
        let web_sprites = env::var_os("ROE_WEB_SPRITES").map(PathBuf::from);
        let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets");
        let mut files = Vec::new();
        collect(&root, &mut files);
        let mut entries: Vec<(String, u64)> = files
            .iter()
            .filter_map(|file| {
                let relative = file.strip_prefix(&root).unwrap();
                let mut name = relative
                    .components()
                    .map(|part| part.as_os_str().to_str().expect("a UTF-8 asset name"))
                    .collect::<Vec<_>>()
                    .join("/");
                if name.starts_with("menu/")
                    && (name.ends_with("-1440.webp") || name.ends_with("-2160.webp"))
                {
                    return None;
                }
                // Production stages full-size WebP scenery and indexed PNG
                // units. Hash the bytes and names shipped by build-site.sh.
                let staged = web_sprites.as_ref().and_then(|root| {
                    let sprite = name.strip_prefix("sprites/")?;
                    let (group, _) = sprite.split_once('/')?;
                    if !sprite.ends_with(".png") {
                        return None;
                    }
                    let file = root.join(sprite);
                    match group {
                        "units" => Some(file),
                        "terrain" | "resources" | "buildings" => {
                            name.truncate(name.len() - 3);
                            name.push_str("webp");
                            Some(file.with_extension("webp"))
                        }
                        _ => None,
                    }
                });
                let file = staged.as_ref().unwrap_or(file);
                let bytes =
                    fs::read(file).unwrap_or_else(|err| panic!("{}: {err}", file.display()));
                Some((name, fnv1a(&bytes)))
            })
            .collect();
        // Sorted as the lookup's binary search compares them.
        entries.sort();
        for (name, hash) in entries {
            writeln!(table, "    ({name:?}, \"{hash:016x}\"),").unwrap();
        }
    }
    table.push_str("]\n");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("asset_versions.rs");
    fs::write(&out, table).unwrap_or_else(|err| panic!("{}: {err}", out.display()));
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|err| panic!("{}: {err}", dir.display()));
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, files);
        } else {
            files.push(path);
        }
    }
}

/// 64-bit FNV-1a. It only has to change when the file does.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
