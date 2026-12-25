//! Browser output. The gesture handler in web.js must resume Web Audio
//! synchronously. Requests made before it is ready are never queued.
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/src/sound/web.js")]
extern "C" {
    type Sink;

    #[wasm_bindgen(js_name = Voice)]
    type JsVoice;

    #[wasm_bindgen(constructor, catch)]
    fn new() -> Result<Sink, JsValue>;

    #[wasm_bindgen(method, catch, js_name = readyForFrame)]
    fn ready(this: &Sink) -> Result<bool, JsValue>;

    #[wasm_bindgen(method, catch)]
    fn prepare(this: &Sink, key: &str, data: &[u8]) -> Result<(), JsValue>;

    #[wasm_bindgen(method, catch)]
    fn play(
        this: &Sink,
        key: &str,
        volume: f32,
        pan: f32,
        speed: f32,
    ) -> Result<Option<JsVoice>, JsValue>;

    #[wasm_bindgen(method, catch)]
    fn forget(this: &Sink, key: &str) -> Result<(), JsValue>;

    #[wasm_bindgen(method, catch)]
    fn dispose(this: &Sink) -> Result<(), JsValue>;

    #[wasm_bindgen(method, catch)]
    fn finished(this: &JsVoice) -> Result<bool, JsValue>;

    #[wasm_bindgen(method, catch)]
    fn set_volume(this: &JsVoice, volume: f32) -> Result<(), JsValue>;

    #[wasm_bindgen(method, catch)]
    fn cancel(this: &JsVoice) -> Result<(), JsValue>;
}

pub(super) struct Output {
    sink: Option<Sink>,
}

impl Output {
    pub(super) fn open() -> Self {
        Self {
            sink: Sink::new().ok(),
        }
    }

    pub(super) fn ready(&self) -> bool {
        self.sink
            .as_ref()
            .and_then(|sink| sink.ready().ok())
            .unwrap_or(false)
    }

    pub(super) fn prepare(&mut self, key: &str, data: &[u8]) {
        if let Some(sink) = self.sink.as_ref() {
            let _ = sink.prepare(key, data);
        }
    }

    pub(super) fn play(&mut self, key: &str, volume: f32, pan: f32, speed: f32) -> Option<Voice> {
        let sink = self.sink.as_ref()?;
        sink.play(key, volume, pan, speed)
            .ok()
            .flatten()
            .map(|inner| Voice { inner })
    }

    pub(super) fn forget(&mut self, key: &str) {
        if let Some(sink) = self.sink.as_ref() {
            let _ = sink.forget(key);
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        if let Some(sink) = self.sink.as_ref() {
            let _ = sink.dispose();
        }
    }
}

#[must_use = "dropping a voice stops its sound"]
pub(super) struct Voice {
    inner: JsVoice,
}

impl Voice {
    pub(super) fn finished(&self) -> bool {
        self.inner.finished().unwrap_or(true)
    }

    pub(super) fn set_volume(&self, volume: f32) {
        let _ = self.inner.set_volume(volume);
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        let _ = self.inner.cancel();
    }
}
