//! Measuring only: what the graphics chip spends on each render pass, and on
//! each kind of thing in the big transparent one.
use alloc::{string::String, sync::Arc, vec::Vec};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use wgpu::*;

const MOST: u32 = 512;
/// Whether passes are timed.
pub static ON: AtomicBool = AtomicBool::new(false);
/// Whether the transparent pass is cut into one per kind of thing.
pub static SPLIT: AtomicBool = AtomicBool::new(false);
/// Kinds left out of the transparent pass (a bit each, see `KINDS`).
pub static SKIP: AtomicU64 = AtomicU64::new(0);
/// Which mode the frames are drawn in now: counted apart.
pub static MODE: AtomicU32 = AtomicU32::new(0);

static NEXT: AtomicU32 = AtomicU32::new(0);
static LABELS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static SET: OnceLock<&'static QuerySet> = OnceLock::new();
/// (mode, passes in order: label, begin, end in ns)
pub static DONE: Mutex<Vec<(u32, Vec<(String, f64, f64)>)>> = Mutex::new(Vec::new());
static OPEN: AtomicU32 = AtomicU32::new(0);

/// Kinds of things by the file name of their fragment shader.
pub static KINDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Things drawn and draws made in the last frame, by kind.
pub static COUNTS: Mutex<Vec<(String, u32, u32)>> = Mutex::new(Vec::new());

pub fn kind(name: &str) -> usize {
    let mut kinds = KINDS.lock().unwrap();
    if let Some(at) = kinds.iter().position(|k| k == name) {
        return at;
    }
    kinds.push(name.into());
    kinds.len() - 1
}

pub fn writes(device: &Device, label: &str) -> Option<RenderPassTimestampWrites<'static>> {
    if !ON.load(Relaxed) || !device.features().contains(Features::TIMESTAMP_QUERY) {
        return None;
    }
    let set = *SET.get_or_init(|| {
        alloc::boxed::Box::leak(alloc::boxed::Box::new(device.create_query_set(
            &QuerySetDescriptor { label: Some("stamps"), ty: QueryType::Timestamp, count: MOST },
        )))
    });
    let at = NEXT.fetch_add(2, Relaxed);
    if at + 2 > MOST {
        return None;
    }
    let mut labels = LABELS.lock().unwrap();
    labels.resize((at / 2) as usize + 1, String::new());
    labels[(at / 2) as usize] = label.into();
    Some(RenderPassTimestampWrites {
        query_set: set,
        beginning_of_pass_write_index: Some(at),
        end_of_pass_write_index: Some(at + 1),
    })
}

pub struct Pending(Buffer, Vec<String>, u32, f32);

/// At the end of a frame, on its last encoder.
pub fn resolve(device: &Device, queue: &Queue, encoder: &mut CommandEncoder) -> Option<Pending> {
    let used = NEXT.swap(0, Relaxed).min(MOST);
    let labels = core::mem::take(&mut *LABELS.lock().unwrap());
    let set = SET.get()?;
    if used == 0 || OPEN.load(Relaxed) > 8 {
        return None;
    }
    let size = u64::from(used) * 8;
    let resolve = device.create_buffer(&BufferDescriptor {
        label: Some("stamps resolve"), size,
        usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let read = device.create_buffer(&BufferDescriptor {
        label: Some("stamps read"), size,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    encoder.resolve_query_set(set, 0..used, &resolve, 0);
    encoder.copy_buffer_to_buffer(&resolve, 0, &read, 0, size);
    Some(Pending(read, labels, MODE.load(Relaxed), queue.get_timestamp_period()))
}

/// Once that encoder is submitted.
pub fn read(pending: Option<Pending>) {
    let Some(Pending(buffer, labels, mode, period)) = pending else { return };
    OPEN.fetch_add(1, Relaxed);
    let buffer = Arc::new(buffer);
    let inside = buffer.clone();
    buffer.slice(..).map_async(MapMode::Read, move |result| {
        OPEN.fetch_sub(1, Relaxed);
        if result.is_err() {
            return;
        }
        {
            let Ok(view) = inside.slice(..).get_mapped_range() else { return };
            let ticks: Vec<u64> = view.chunks_exact(8).map(|b| u64::from_le_bytes(b.try_into().unwrap())).collect();
            let ns = |i: usize| ticks[i] as f64 * f64::from(period);
            let passes = labels.into_iter().enumerate().map(|(i, label)| (label, ns(2 * i), ns(2 * i + 1))).collect();
            DONE.lock().unwrap().push((mode, passes));
        }
        inside.unmap();
    });
}
