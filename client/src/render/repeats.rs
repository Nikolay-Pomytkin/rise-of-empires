//! Leaves out what tells the browser's WebGL something it knows already
//! (`repeats.js`).

use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/src/render/repeats.js")]
extern "C" {
    /// To be called before the game asks for its WebGL context.
    #[wasm_bindgen(js_name = leaveOutRepeats)]
    pub fn leave_out_repeats();
}
