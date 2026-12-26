//! Unit sheets on their way into the game: which to fetch and which to
//! decode next, and how much of it in a frame.
//!
//! A sheet is up to 2048 pixels a side, and a late match draws from hundreds.
//! So the sheets that units in view are drawn from come first. Decoding one
//! takes some ten milliseconds on a fast computer and several times that on a
//! slow one. Desktop does so on the threads that read the files. A page has
//! one thread, and whatever it decodes holds the game up: there each is
//! decoded a few rows at a time, as the frame allows.
//!
//! Players are shipped 8-bit PNGs with a palette each
//! (`scripts/pack-units.py`), and they are kept that way: a byte a pixel
//! where full colour takes four, with the colours looked up as they are drawn
//! ([`super::SheetMaterial`]). The original sheets, which a build in a
//! checkout has, are in full colour. They come the same way and are then
//! sprites like any other. A file says itself which of the two it is.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Weak};

use bevy::asset::io::Reader;
use bevy::asset::{AssetHandleProvider, AssetLoader, LoadContext, RenderAssetUsages, StrongHandle};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use png::{BitDepth, ColorType, Transformations};

use super::ink::{Ink, BLOCK};

/// How many sheets are on their way or waiting to be decoded at once, not
/// counting those wanted right away: enough to keep a fast connection busy,
/// and few enough that one wanted right away never has long to wait. On
/// desktop enough to keep every thread that reads files busy for a frame.
const AT_ONCE: usize = if cfg!(target_arch = "wasm32") {
    16
} else {
    128
};

/// Rows decoded between two looks at the clock.
const ROWS: usize = BLOCK;

/// A unit sheet as the asset server hands it over.
#[derive(Asset, TypePath)]
pub enum SheetFile {
    /// The file as it was fetched: a page decodes it in its own time.
    Fetched(Vec<u8>),
    /// Decoded already, off the main thread.
    Decoded(Decoded),
}

/// A sheet's picture, and what goes with it if that has a byte a pixel.
pub struct Decoded {
    picture: Image,
    key: Option<Key>,
}

/// How to read a sheet with a byte a pixel.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Key {
    /// 256 colours, four bytes each.
    pub palette: Vec<u8>,
    /// Where there is anything on it.
    pub ink: Ink,
}

impl Decoded {
    /// All of `file` in one go.
    fn from_file(file: Vec<u8>) -> Result<Self, String> {
        let mut decoder = Decoder::new(file)?;
        decoder.advance(|| false)?;
        Ok(decoder.finish())
    }

    /// Put it among the `images`, as the sheet `id`.
    fn place(self, images: &mut Assets<Image>, id: AssetId<Image>) -> Result<Picture, String> {
        // One let go of a moment ago has no place to go to.
        images
            .insert(id, self.picture)
            .map_err(|err| err.to_string())?;
        let indexed = |key: Key| Picture::Indexed(Arc::new(key));
        Ok(self.key.map_or(Picture::FullColour, indexed))
    }
}

/// Reads a [`SheetFile`]. The asset server finds it by the type asked for, so
/// it takes no other PNG.
#[derive(Default, TypePath)]
pub struct SheetFileLoader;

impl AssetLoader for SheetFileLoader {
    type Asset = SheetFile;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _: &(),
        _: &mut LoadContext<'_>,
    ) -> Result<SheetFile, std::io::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        if cfg!(target_arch = "wasm32") {
            return Ok(SheetFile::Fetched(bytes));
        }
        Decoded::from_file(bytes)
            .map(SheetFile::Decoded)
            .map_err(std::io::Error::other)
    }
}

/// How soon a sheet is wanted, soonest first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Wanted {
    /// A unit in view is drawn from it.
    Now,
    /// The match waits for it before it goes on.
    First,
    /// A unit the player would see on moving the view is drawn from it.
    Next,
    /// A unit in view may turn to it at any moment.
    Soon,
    #[default]
    Later,
    /// Only a trainer, with no unit or local order, asks for this pose.
    Prewarm,
}

/// What is known of a sheet that was asked for.
#[derive(Clone, PartialEq, Debug)]
pub enum Picture {
    Coming,
    /// Here, a byte a pixel, which is a place in its palette.
    Indexed(Arc<Key>),
    /// Here, in full colour.
    FullColour,
    /// It could not be fetched or read.
    Missing,
}

/// The unit sheets that were asked for.
pub struct Sheets {
    handles: AssetHandleProvider,
    known: HashMap<AssetId<Image>, Known>,
    /// The ones still held, by path: several units may share one (a siege
    /// engine afloat).
    paths: HashMap<String, Weak<StrongHandle>>,
    /// The ones on their way, as they were asked for.
    coming: Vec<Coming>,
    arrivals: u64,
    /// Take in a sheet again when its file changes. A developer's build
    /// watches them.
    watching: bool,
}

struct Known {
    held: Weak<StrongHandle>,
    picture: Picture,
    /// Its file, if anyone watches it.
    file: Option<Handle<SheetFile>>,
}

struct Coming {
    id: AssetId<Image>,
    path: String,
    held: Weak<StrongHandle>,
    wanted: Wanted,
    /// Spare poses of the opening workers, unless actually in use.
    stagger: bool,
    stage: Stage,
}

enum Stage {
    Asked,
    Fetching(Handle<SheetFile>),
    /// Fetched. Its decoder is made when its turn comes: that holds the
    /// whole picture, some twenty times as much.
    Fetched(Vec<u8>),
    Decoding(Box<Decoder>),
}

impl Sheets {
    pub fn new(handles: AssetHandleProvider, watching: bool) -> Self {
        Self {
            handles,
            known: HashMap::new(),
            paths: HashMap::new(),
            coming: Vec::new(),
            arrivals: 0,
            watching,
        }
    }

    /// The sheet at `path`, on its way until [`Self::picture`] says it is
    /// here. It is called off once nothing holds the handle.
    pub fn ask(&mut self, path: &str) -> Handle<Image> {
        if let Some(held) = self.paths.get(path).and_then(Weak::upgrade) {
            return Handle::Strong(held);
        }
        let handle = self.handles.reserve_handle().typed::<Image>();
        if let Handle::Strong(strong) = &handle {
            let held = Arc::downgrade(strong);
            let id = handle.id();
            self.paths.insert(path.to_owned(), held.clone());
            self.known.insert(
                id,
                Known {
                    held: held.clone(),
                    picture: Picture::Coming,
                    file: None,
                },
            );
            self.coming.push(Coming {
                id,
                path: path.to_owned(),
                held,
                wanted: Wanted::default(),
                stagger: false,
                stage: Stage::Asked,
            });
        }
        handle
    }

    /// What is known of `id`, if it is a unit sheet.
    pub fn picture(&self, id: AssetId<Image>) -> Option<&Picture> {
        self.known.get(&id).map(|known| &known.picture)
    }

    /// Whether `id` is a unit sheet still on its way.
    pub fn awaits(&self, id: AssetId<Image>) -> bool {
        self.picture(id) == Some(&Picture::Coming)
    }

    /// Whether every sheet that was asked for is here.
    pub fn all_here(&self) -> bool {
        self.coming.is_empty()
    }

    /// Whether a unit the player can see, here or on moving the view, has
    /// nothing to be drawn from yet.
    pub fn seen_waits(&self) -> bool {
        self.coming
            .iter()
            .any(|sheet| matches!(sheet.wanted, Wanted::Now | Wanted::Next))
    }

    /// Rises each time a sheet is settled, here or missing.
    pub fn arrivals(&self) -> u64 {
        self.arrivals
    }

    /// Say how soon each sheet on its way is wanted.
    pub fn rank(&mut self, wanted: impl Fn(AssetId<Image>) -> Wanted) {
        for sheet in &mut self.coming {
            sheet.wanted = wanted(sheet.id);
        }
    }

    /// Have the sheet at `id` here at once, without a file.
    #[cfg(test)]
    pub fn arrive(&mut self, id: AssetId<Image>) {
        if let Some(known) = self.known.get_mut(&id) {
            known.picture = Picture::Indexed(default());
            self.arrivals += 1;
        }
        self.drop_settled();
    }

    /// The file of the sheet at `id`, while it is on its way.
    #[cfg(test)]
    pub fn path(&self, id: AssetId<Image>) -> Option<&str> {
        let sheet = self.coming.iter().find(|sheet| sheet.id == id)?;
        Some(&sheet.path)
    }

    /// How soon the sheet at `id` is wanted, while it is on its way.
    #[cfg(test)]
    pub fn wanted(&self, id: AssetId<Image>) -> Option<Wanted> {
        let sheet = self.coming.iter().find(|sheet| sheet.id == id)?;
        Some(sheet.wanted)
    }

    /// Forget the sheets nothing holds any more, on their way or not.
    pub fn let_go(&mut self) {
        let held = |held: &Weak<StrongHandle>| held.strong_count() > 0;
        self.coming.retain(|sheet| held(&sheet.held));
        self.known.retain(|_, known| held(&known.held));
        self.paths.retain(|_, sheet| held(sheet));
    }

    /// Spare poses of these citizens leave room for the first order. New
    /// units that join the game later use the ordinary limit.
    pub fn stagger_opening(&mut self, citizen: impl Fn(AssetId<Image>) -> bool) {
        for sheet in &mut self.coming {
            sheet.stagger |= citizen(sheet.id);
        }
    }

    /// Leave bandwidth for workers before speculating on unbuilt buildings.
    /// A missing reply cannot hold this up once the last jobs are on the way.
    pub fn jobs_queued(&self) -> bool {
        self.coming
            .iter()
            .any(|sheet| sheet.stagger && matches!(sheet.stage, Stage::Asked))
    }

    /// A chosen workplace needs its worker as soon as it finishes. Its
    /// base and team colour can use the normal slots during construction.
    pub fn expect_job(&mut self, base: AssetId<Image>, team: Option<AssetId<Image>>) {
        for sheet in &mut self.coming {
            if sheet.id == base || Some(sheet.id) == team {
                sheet.stagger = false;
            }
        }
    }

    /// Fetch the sheets wanted soonest, by `load`. A displayed pose or a
    /// file the match waits for always goes straight through.
    pub fn fetch(&mut self, opening: bool, mut load: impl FnMut(&str) -> Handle<SheetFile>) {
        // Stable: among those wanted as soon, first asked, first served.
        self.coming.sort_by_key(|sheet| sheet.wanted);
        let mut places = AT_ONCE;
        let mut spare = if opening { 0 } else { 2_usize };
        for sheet in &self.coming {
            if !matches!(sheet.stage, Stage::Asked) {
                places = places.saturating_sub(1);
                if sheet.stagger {
                    spare = spare.saturating_sub(1);
                }
            }
        }
        for sheet in &mut self.coming {
            if !matches!(sheet.stage, Stage::Asked) {
                continue;
            }
            if sheet.wanted > Wanted::First {
                if places == 0 {
                    break;
                }
                if sheet.stagger && sheet.wanted > Wanted::Next {
                    if spare == 0 {
                        continue;
                    }
                    spare -= 1;
                }
                places -= 1;
            }
            sheet.stage = Stage::Fetching(load(&sheet.path));
        }
    }

    /// Take in the files that have come, and put the sheets that came decoded
    /// among the `images`. `failed` tells a file that never will.
    pub fn take_in(
        &mut self,
        files: &mut Assets<SheetFile>,
        images: &mut Assets<Image>,
        failed: impl Fn(&Handle<SheetFile>) -> bool,
    ) {
        for sheet in &mut self.coming {
            let Stage::Fetching(file) = &sheet.stage else {
                continue;
            };
            let outcome = match files.remove(file) {
                Some(SheetFile::Fetched(bytes)) => {
                    sheet.stage = Stage::Fetched(bytes);
                    continue;
                }
                Some(SheetFile::Decoded(decoded)) => decoded.place(images, sheet.id),
                None if failed(file) => Err("it could not be fetched".to_owned()),
                None => continue,
            };
            if self.watching {
                if let Some(known) = self.known.get_mut(&sheet.id) {
                    known.file = Some(file.clone());
                }
            }
            settle(&mut self.known, &mut self.arrivals, sheet, outcome);
        }
        self.drop_settled();
    }

    /// Take in the sheets whose files have changed since they came. Returns
    /// whether there were any.
    pub fn renew(&mut self, files: &mut Assets<SheetFile>, images: &mut Assets<Image>) -> bool {
        let before = self.arrivals;
        for (&id, known) in &mut self.known {
            let changed = known.file.as_ref().and_then(|file| files.remove(file));
            if let Some(SheetFile::Decoded(decoded)) = changed {
                if let Ok(picture) = decoded.place(images, id) {
                    known.picture = picture;
                    self.arrivals += 1;
                }
            }
        }
        self.arrivals != before
    }

    /// Decode the sheets wanted soonest until time is `over`, and put each
    /// that is done among the `images`. A few rows are decoded even so.
    pub fn decode(&mut self, images: &mut Assets<Image>, mut over: impl FnMut() -> bool) {
        self.coming.sort_by_key(|sheet| sheet.wanted);
        for sheet in &mut self.coming {
            if let Stage::Fetched(file) = &mut sheet.stage {
                match Decoder::new(std::mem::take(file)) {
                    Ok(decoder) => sheet.stage = Stage::Decoding(Box::new(decoder)),
                    Err(problem) => {
                        settle(&mut self.known, &mut self.arrivals, sheet, Err(problem));
                        continue;
                    }
                }
            }
            let Stage::Decoding(decoder) = &mut sheet.stage else {
                continue;
            };
            let (time_left, outcome) = match decoder.advance(&mut over) {
                Ok(Progress::OutOfTime) => break,
                Ok(Progress::Done { time_left }) => {
                    (time_left, decoder.finish().place(images, sheet.id))
                }
                Err(problem) => (true, Err(problem)),
            };
            settle(&mut self.known, &mut self.arrivals, sheet, outcome);
            if !time_left {
                break;
            }
        }
        self.drop_settled();
    }

    /// Take the sheets that are settled off the list.
    fn drop_settled(&mut self) {
        let known = &self.known;
        self.coming.retain(|sheet| {
            known
                .get(&sheet.id)
                .is_some_and(|known| known.picture == Picture::Coming)
        });
    }
}

/// Note how a sheet's journey ended.
fn settle(
    known: &mut HashMap<AssetId<Image>, Known>,
    arrivals: &mut u64,
    sheet: &Coming,
    outcome: Result<Picture, String>,
) {
    let picture = outcome.unwrap_or_else(|problem| {
        warn!("No unit sheet {}: {problem}", sheet.path);
        Picture::Missing
    });
    if let Some(known) = known.get_mut(&sheet.id) {
        known.picture = picture;
    }
    *arrivals += 1;
}

/// A PNG being decoded: into a byte a pixel if it has a palette, else four.
struct Decoder {
    png: png::Reader<Cursor<Vec<u8>>>,
    size: UVec2,
    key: Option<Key>,
    /// Bytes in a decoded row.
    row: usize,
    pixels: Vec<u8>,
    done: usize,
}

enum Progress {
    OutOfTime,
    Done { time_left: bool },
}

impl Decoder {
    fn new(file: Vec<u8>) -> Result<Self, String> {
        let problem = |err: png::DecodingError| err.to_string();
        let mut png = png::Decoder::new(Cursor::new(file));
        let info = png.read_header_info().map_err(problem)?;
        let indexed = (info.color_type, info.bit_depth) == (ColorType::Indexed, BitDepth::Eight);
        if !indexed {
            png.set_transformations(Transformations::ALPHA | Transformations::STRIP_16);
        }
        let png = png.read_info().map_err(problem)?;
        let info = png.info();
        let kind = if indexed {
            ColorType::Indexed
        } else {
            ColorType::Rgba
        };
        if info.interlaced || png.output_color_type() != (kind, BitDepth::Eight) {
            return Err(format!(
                "{:?} at {:?} bits is no sheet",
                info.color_type, info.bit_depth
            ));
        }
        let size = UVec2::new(info.width, info.height);
        let row = png
            .output_line_size(size.x)
            .ok_or_else(|| "it is too wide".to_owned())?;
        Ok(Self {
            key: indexed.then(|| Key {
                palette: palette(info),
                ink: Ink::default(),
            }),
            size,
            row,
            pixels: vec![0; row * size.y as usize],
            done: 0,
            png,
        })
    }

    /// Decode a few rows, and more until time is `over`.
    fn advance(&mut self, mut over: impl FnMut() -> bool) -> Result<Progress, String> {
        loop {
            let from = self.done;
            let to = (from + ROWS * self.row).min(self.pixels.len());
            for row in self.pixels[from..to].chunks_exact_mut(self.row) {
                match self.png.read_row(row) {
                    Ok(Some(_)) => {}
                    Ok(None) => return Err("it is cut short".to_owned()),
                    Err(err) => return Err(err.to_string()),
                }
            }
            self.done = to;
            if let Some(Key { palette, ink }) = &mut self.key {
                // In its corner a sheet is empty.
                let corner = self.pixels[0];
                if palette[usize::from(corner) * 4 + 3] == 0 {
                    ink.note(&self.pixels[from..to], self.row, corner);
                }
            }
            let time_left = !over();
            if self.done == self.pixels.len() {
                return Ok(Progress::Done { time_left });
            }
            if !time_left {
                return Ok(Progress::OutOfTime);
            }
        }
    }

    /// The sheet, once all of it is decoded.
    fn finish(&mut self) -> Decoded {
        let key = self.key.take();
        let format = match key {
            Some(_) => TextureFormat::R8Unorm,
            None => TextureFormat::Rgba8UnormSrgb,
        };
        let picture = Image::new(
            Extent3d {
                width: self.size.x,
                height: self.size.y,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            std::mem::take(&mut self.pixels),
            format,
            // Only ever drawn (units are picked by box, not by pixel): no
            // copy stays in main memory.
            RenderAssetUsages::RENDER_WORLD,
        );
        Decoded { picture, key }
    }
}

/// The 256 colours of an 8-bit PNG, four bytes each. A PNG keeps their
/// opacity apart, for as many as aren't solid.
fn palette(info: &png::Info) -> Vec<u8> {
    let colours = info.palette.as_deref().unwrap_or_default();
    let opacity = info.trns.as_deref().unwrap_or_default();
    let mut palette = vec![0; 256 * 4];
    for (i, (to, rgb)) in palette
        .chunks_exact_mut(4)
        .zip(colours.chunks_exact(3))
        .enumerate()
    {
        to[..3].copy_from_slice(rgb);
        to[3] = opacity.get(i).copied().unwrap_or(255);
    }
    palette
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};

    fn png_of(kind: ColorType, size: UVec2, pixels: &[u8]) -> Vec<u8> {
        let mut file = Vec::new();
        let mut png = png::Encoder::new(&mut file, size.x, size.y);
        png.set_color(kind);
        png.set_depth(BitDepth::Eight);
        if kind == ColorType::Indexed {
            // As a packed sheet has it: 200 colours, the first 50 of them
            // more or less see-through.
            png.set_palette(
                (0..200u8)
                    .flat_map(|i| [i, 255 - i, i / 2])
                    .collect::<Vec<_>>(),
            );
            png.set_trns((0..50u8).map(|i| i * 5).collect::<Vec<_>>());
        }
        let mut png = png.write_header().unwrap();
        png.write_image_data(pixels).unwrap();
        png.finish().unwrap();
        file
    }

    const SIZE: UVec2 = UVec2::new(48, 80);

    fn sheet() -> Vec<u8> {
        let pixels: Vec<u8> = (0..SIZE.x * SIZE.y).map(|i| (i * 7 % 200) as u8).collect();
        png_of(ColorType::Indexed, SIZE, &pixels)
    }

    /// Sheets that are asked for, and the files they come as.
    struct Page {
        sheets: Sheets,
        images: Assets<Image>,
        files: Assets<SheetFile>,
        /// What was fetched, in order.
        fetched: Vec<(String, Handle<SheetFile>)>,
    }

    impl Page {
        fn new() -> Self {
            let images = Assets::<Image>::default();
            Self {
                sheets: Sheets::new(images.get_handle_provider(), false),
                images,
                files: Assets::default(),
                fetched: Vec::new(),
            }
        }

        /// Fetch what is due, and have all of it come.
        fn fetch(&mut self) -> Vec<String> {
            self.fetch_during(false)
        }

        fn fetch_during(&mut self, opening: bool) -> Vec<String> {
            let from = self.fetched.len();
            let files = self.files.get_handle_provider();
            let fetched = &mut self.fetched;
            self.sheets.fetch(opening, |path| {
                let file = files.reserve_handle().typed::<SheetFile>();
                fetched.push((path.to_owned(), file.clone()));
                file
            });
            for (_, file) in &self.fetched[from..] {
                let fetched = SheetFile::Fetched(sheet());
                self.files.insert(file.id(), fetched).unwrap();
            }
            self.sheets
                .take_in(&mut self.files, &mut self.images, |_| false);
            self.fetched[from..]
                .iter()
                .map(|(path, _)| path.clone())
                .collect()
        }

        fn come(&self, sheet: &Handle<Image>) -> bool {
            matches!(self.sheets.picture(sheet.id()), Some(Picture::Indexed(_)))
        }
    }

    #[test]
    fn an_8_bit_sheet_holds_the_colours_the_engine_would_have_made_of_it() {
        let mut page = Page::new();
        let handle = page.sheets.ask("a.png");
        assert!(page.sheets.awaits(handle.id()));
        page.fetch();
        page.sheets.decode(&mut page.images, || false);
        let Some(Picture::Indexed(key)) = page.sheets.picture(handle.id()).cloned() else {
            panic!("not taken for an 8-bit sheet");
        };
        let sheet_image = page.images.get(&handle).unwrap();
        assert_eq!(sheet_image.size(), SIZE);
        assert_eq!(
            sheet_image.texture_descriptor.format,
            TextureFormat::R8Unorm
        );
        assert_eq!(key.palette.len(), 256 * 4);
        let ours: Vec<u8> = sheet_image
            .data
            .iter()
            .flatten()
            .flat_map(|&index| key.palette[usize::from(index) * 4..][..4].to_vec())
            .collect();
        let theirs = Image::from_buffer(
            &sheet(),
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::Default,
            RenderAssetUsages::all(),
        )
        .unwrap();
        assert_eq!(
            theirs.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb
        );
        assert!(theirs.data.unwrap() == ours);
    }

    #[test]
    fn a_sheet_tells_where_there_is_anything_on_it() {
        let ink = |spots: &[(u32, u8)]| {
            // Place 0 is see-through, and 60 is solid.
            let mut pixels = vec![0; (SIZE.x * SIZE.y) as usize];
            for &(at, colour) in spots {
                pixels[at as usize] = colour;
            }
            let file = png_of(ColorType::Indexed, SIZE, &pixels);
            let mut decoder = Decoder::new(file).unwrap();
            while let Progress::OutOfTime = decoder.advance(|| true).unwrap() {}
            decoder.finish().key.unwrap().ink
        };
        let (first, last) = (UVec2::ZERO, SIZE - 1);
        let middle = ink(&[(33 * SIZE.x + 20, 60)]).within(first, last);
        assert_eq!(middle, (UVec2::new(15, 31), UVec2::new(32, 48)));
        // One that isn't empty in its corner can't be told from full, however
        // much of it is like the corner.
        let top: Vec<_> = (0..16 * SIZE.x).map(|at| (at, 60)).collect();
        assert_eq!(ink(&top).within(first, last), (first, last));
    }

    #[test]
    fn a_sheet_in_full_colour_stays_in_full_colour() {
        let pixels: Vec<u8> = (0..SIZE.x * SIZE.y * 4).map(|i| (i % 251) as u8).collect();
        let file = png_of(ColorType::Rgba, SIZE, &pixels);
        let mut decoder = Decoder::new(file).unwrap();
        while let Progress::OutOfTime = decoder.advance(|| true).unwrap() {}
        let Decoded { picture, key } = decoder.finish();
        assert!(key.is_none());
        assert_eq!(
            picture.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb
        );
        assert!(picture.data.unwrap() == pixels);
        // One without transparency is given it.
        let solid = png_of(
            ColorType::Rgb,
            SIZE,
            &pixels[..(SIZE.x * SIZE.y * 3) as usize],
        );
        let mut decoder = Decoder::new(solid).unwrap();
        assert!(matches!(
            decoder.advance(|| false),
            Ok(Progress::Done { time_left: true })
        ));
        assert_eq!(decoder.finish().picture.data.unwrap()[3], 255);
    }

    #[test]
    fn a_frame_decodes_a_few_rows_and_the_next_goes_on_from_there() {
        let mut page = Page::new();
        let handle = page.sheets.ask("a.png");
        page.fetch();
        let frames = SIZE.y as usize / ROWS;
        for _ in 1..frames {
            page.sheets.decode(&mut page.images, || true);
            assert!(!page.come(&handle));
            assert!(page.images.get(&handle).is_none());
        }
        let before = page.sheets.arrivals();
        page.sheets.decode(&mut page.images, || true);
        assert!(page.come(&handle) && page.images.get(&handle).is_some());
        assert_eq!(page.sheets.arrivals(), before + 1);
        assert!(page.sheets.all_here());
    }

    #[test]
    fn the_first_order_overtakes_spare_poses_and_the_rest_keep_coming() {
        let mut page = Page::new();
        let opening =
            ["idle", "chop", "row", "mine", "pick", "fall"].map(|name| page.sheets.ask(name));
        page.sheets
            .stagger_opening(|id| opening.iter().any(|sheet| sheet.id() == id));
        page.sheets.rank(|id| {
            if id == opening[0].id() {
                Wanted::First
            } else {
                Wanted::Soon
            }
        });
        assert_eq!(page.fetch_during(true), ["idle"]);
        page.sheets.decode(&mut page.images, || false);
        assert!(page.fetch_during(true).is_empty());
        // A visible miner gets both layers without waiting behind other jobs.
        assert_eq!(page.fetch(), ["chop", "row"]);
        assert!(page.fetch().is_empty());
        page.sheets.rank(|id| {
            if id == opening[3].id() || id == opening[4].id() {
                Wanted::Now
            } else {
                Wanted::Soon
            }
        });
        assert_eq!(page.fetch(), ["mine", "pick"]);
        let recruit = page.sheets.ask("recruit");
        assert_eq!(page.fetch(), ["recruit"]);
        page.sheets.decode(&mut page.images, || false);
        assert!(page.come(&recruit));
        assert!(page.sheets.jobs_queued());
        assert_eq!(page.fetch(), ["fall"]);
        assert!(!page.sheets.jobs_queued());
        page.sheets.decode(&mut page.images, || false);
        assert!(page.sheets.all_here());
        assert!(opening.iter().all(|image| page.come(image)));
    }

    #[test]
    fn what_is_in_view_comes_first_even_when_it_is_asked_for_last() {
        let mut page = Page::new();
        let last = AT_ONCE + 23;
        let others: Vec<_> = (0..=last)
            .map(|i| page.sheets.ask(&format!("{i}.png")))
            .collect();
        // They come a few at a time, in the order they were asked for.
        assert_eq!(page.fetch().len(), AT_ONCE);
        assert_eq!(page.fetch().len(), 0);
        page.sheets.decode(&mut page.images, || true);
        // One of them is half done when a unit comes into view.
        let seen = page.sheets.ask("seen.png");
        let held = page.sheets.ask("held.png");
        let rank = |id| match id {
            id if id == seen.id() => Wanted::Now,
            id if id == held.id() => Wanted::First,
            id if id == others[last].id() => Wanted::Next,
            _ => Wanted::Later,
        };
        page.sheets.rank(rank);
        assert!(page.sheets.seen_waits());
        assert_eq!(page.fetch(), ["seen.png", "held.png"]);
        for _ in 0..SIZE.y as usize / ROWS {
            assert!(!page.come(&seen));
            page.sheets.decode(&mut page.images, || true);
        }
        assert!(page.come(&seen) && !page.come(&held));
        page.sheets.decode(&mut page.images, || false);
        assert!(page.come(&held) && others[..AT_ONCE].iter().all(|other| page.come(other)));
        // Then the ones the view would show if it moved.
        assert_eq!(page.fetch()[0], format!("{last}.png"));
        page.sheets.decode(&mut page.images, || false);
        assert!(!page.sheets.seen_waits());
        page.fetch();
        page.sheets.decode(&mut page.images, || false);
        assert!(page.sheets.all_here() && others.iter().all(|other| page.come(other)));
        assert_eq!(page.fetched.len(), last + 3);
    }

    #[test]
    fn a_sheet_is_asked_for_once_while_anyone_holds_it() {
        let mut page = Page::new();
        let a = page.sheets.ask("a.png");
        assert_eq!(page.sheets.ask("a.png"), a);
        page.fetch();
        page.sheets.decode(&mut page.images, || false);
        assert_eq!(page.sheets.ask("a.png"), a);
        assert!(page.sheets.all_here());
        // Let go of, it is forgotten; asked for again, it comes again.
        let id = a.id();
        drop(a);
        page.sheets.let_go();
        assert_eq!(page.sheets.picture(id), None);
        let again = page.sheets.ask("a.png");
        assert!(again.id() != id && page.sheets.awaits(again.id()));
    }

    #[test]
    fn nothing_is_decoded_for_nobody() {
        let mut page = Page::new();
        let a = page.sheets.ask("a.png");
        let b = page.sheets.ask("b.png");
        page.fetch();
        page.sheets.decode(&mut page.images, || true);
        drop(a);
        page.sheets.let_go();
        page.sheets.decode(&mut page.images, || false);
        assert!(page.come(&b) && page.sheets.all_here());
        assert_eq!(page.images.len(), 1);
    }

    #[test]
    fn a_sheet_that_never_comes_holds_nothing_up() {
        let mut page = Page::new();
        let lost = page.sheets.ask("lost.png");
        let broken = page.sheets.ask("broken.png");
        let good = page.sheets.ask("good.png");
        page.sheets.rank(|_| Wanted::Now);
        let files = page.files.get_handle_provider();
        let mut fetched = Vec::new();
        page.sheets.fetch(false, |_| {
            fetched.push(files.reserve_handle().typed::<SheetFile>());
            fetched.last().unwrap().clone()
        });
        let half = sheet()[..sheet().len() / 2].to_vec();
        for (file, bytes) in fetched[1..].iter().zip([half, sheet()]) {
            page.files
                .insert(file.id(), SheetFile::Fetched(bytes))
                .unwrap();
        }
        let never = fetched[0].clone();
        page.sheets
            .take_in(&mut page.files, &mut page.images, |file| *file == never);
        page.sheets.decode(&mut page.images, || false);
        assert!(page.come(&good));
        for gone in [&lost, &broken] {
            assert_eq!(page.sheets.picture(gone.id()), Some(&Picture::Missing));
        }
        assert!(page.sheets.all_here() && !page.sheets.seen_waits());
    }

    #[test]
    fn a_sheet_that_comes_decoded_is_here_at_once_and_again_when_its_file_changes() {
        let mut page = Page::new();
        page.sheets.watching = true;
        let handle = page.sheets.ask("a.png");
        let file = page.files.reserve_handle();
        page.sheets.fetch(false, |_| file.clone());
        let decoded = |file: Vec<u8>| SheetFile::Decoded(Decoded::from_file(file).unwrap());
        page.files.insert(file.id(), decoded(sheet())).unwrap();
        page.sheets
            .take_in(&mut page.files, &mut page.images, |_| false);
        assert!(page.come(&handle) && page.sheets.all_here());
        assert_eq!(page.images.get(&handle).unwrap().size(), SIZE);

        // A developer saves it anew, in full colour and another size.
        let before = page.sheets.arrivals();
        assert!(!page.sheets.renew(&mut page.files, &mut page.images));
        assert_eq!(page.sheets.arrivals(), before);
        let size = UVec2::new(8, 4);
        let anew = png_of(ColorType::Rgba, size, &[7; 8 * 4 * 4]);
        page.files.insert(file.id(), decoded(anew)).unwrap();
        assert!(page.sheets.renew(&mut page.files, &mut page.images));
        assert_eq!(page.sheets.arrivals(), before + 1);
        assert_eq!(page.sheets.picture(handle.id()), Some(&Picture::FullColour));
        assert_eq!(page.images.get(&handle).unwrap().size(), size);
    }
}
