import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

// The browser gets an ES module through wasm-bindgen. Load it as ESM even
// under Node 20 with no package.json.
const code = readFileSync(new URL("../client/src/sound/web.js", import.meta.url));
const { Sink } = await import("data:text/javascript;base64," + code.toString("base64"));

class Context {
  state = "suspended";
  decodes = [];
  async resume() { this.state = "running"; }
  async close() { this.state = "closed"; }
  async suspend() {
    await Promise.resolve();
    this.state = "suspended";
  }
  decodeAudioData(bytes) {
    return new Promise(resolve => this.decodes.push({ bytes, resolve }));
  }
  createBufferSource() {
    return {
      playbackRate: {}, connect() {}, disconnect() {},
      start() { this.playing = true; },
      stop() { this.playing = false; },
    };
  }
  createGain() {
    return {
      gain: { setTargetAtTime(v) { this.value = v; } },
      connect() {}, disconnect() {},
    };
  }
  createStereoPanner() { return { pan: {}, connect() {}, disconnect() {} }; }
}

function setup() {
  globalThis.window = new EventTarget();
  globalThis.document = new EventTarget();
  globalThis.AudioContext = Context;
  return new Sink();
}

test("no audio before input, pending decodes cannot revive a forgotten clip", async () => {
  const sink = setup();
  assert.equal(sink.ready(), false);
  assert.equal(sink.ctx, undefined);
  window.dispatchEvent(new Event("pointerdown"));
  assert.ok(sink.ready());
  const bytes = Uint8Array.of(3);
  sink.prepare("bow", bytes);
  bytes.fill(0);
  sink.forget("bow");
  sink.prepare("bow", bytes);
  const [old, current] = sink.ctx.decodes;
  assert.equal(new Uint8Array(old.bytes)[0], 3);
  old.resolve({ numberOfChannels: 2 });
  await Promise.resolve();
  assert.equal(sink.play("bow", 1, 0, 1), undefined);
  current.resolve({ numberOfChannels: 1 });
  await Promise.resolve();
  assert.equal(sink.voices.size, 0);
  const voice = sink.play("bow", 0.4, -0.7, 0.94);
  assert.equal(voice.panner.pan.value, -0.7);
  assert.equal(voice.source.playbackRate.value, 0.94);
  voice.set_volume(0.23);
  assert.equal(voice.gain.gain.value, 0.23);
  voice.source.onended();
  assert.ok(voice.finished());
  sink.dispose();
});

test("a tab switch drops old effects, preserves music and recovers from a late suspend", async () => {
  const sink = setup();
  window.dispatchEvent(new Event("keydown"));
  for (const [key, channels] of [["order", 1], ["hearth", 2], ["skirmish_a", 2], ["ranks", 2], ["voice_romans_move", 1]]) {
    sink.prepare(key, Uint8Array.of(1));
    sink.ctx.decodes.at(-1).resolve({ numberOfChannels: channels });
  }
  await Promise.resolve();
  const track = sink.play("hearth", 1, 0, 1);
  const accent = sink.play("skirmish_a", 1, 0, 1);
  const order = sink.play("order", 1, 0, 1);
  const reply = sink.play("voice_romans_move", 0.35, 0, 1);
  const field = sink.play("ranks", 0.2, 0, 1);
  assert.equal(reply.source.playbackRate.value, 1);
  assert.equal(field.panner, undefined);
  assert.equal(track.panner, undefined);
  assert.equal(accent.panner, undefined);
  document.hidden = true;
  document.dispatchEvent(new Event("visibilitychange"));
  assert.equal(sink.ready(), false);
  assert.ok(order.finished());
  assert.ok(accent.finished());
  assert.ok(field.finished());
  assert.ok(reply.finished());
  assert.equal(sink.play("order", 1, 0, 1), undefined);
  document.hidden = false;
  document.dispatchEvent(new Event("visibilitychange"));
  await new Promise(resolve => setImmediate(resolve));
  assert.ok(sink.ready());
  // No frame ran while hidden. The mixer must still clear pending alerts.
  assert.equal(sink.readyForFrame(), false);
  assert.equal(sink.readyForFrame(), true);
  assert.equal(track.finished(), false);
  sink.dispose();
  assert.ok(track.finished());
  window.dispatchEvent(new Event("touchend"));
  assert.equal(sink.ready(), false);
});

test("two stretches of a stereo bed overlap, outlast a tab switch and end one by one", async () => {
  const sink = setup();
  window.dispatchEvent(new Event("keydown"));
  sink.prepare("sea", Uint8Array.of(1));
  sink.ctx.decodes.at(-1).resolve({ numberOfChannels: 2 });
  await Promise.resolve();
  const first = sink.play("sea", 0.1, 0, 1);
  const second = sink.play("sea", 0.1, 0, 1);
  assert.notEqual(first.source, second.source);
  document.hidden = true;
  document.dispatchEvent(new Event("visibilitychange"));
  assert.equal(sink.readyForFrame(), false);
  document.hidden = false;
  document.dispatchEvent(new Event("visibilitychange"));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(sink.readyForFrame(), true);
  assert.equal(sink.voices.size, 2);
  first.source.onended();
  assert.ok(first.finished());
  assert.equal(second.finished(), false);
  second.cancel();
  assert.equal(sink.voices.size, 0);
  sink.dispose();
});

test("device denial stays silent and can be retried on another gesture", () => {
  const sink = setup();
  globalThis.AudioContext = class { constructor() { throw new Error("blocked"); } };
  window.dispatchEvent(new Event("touchend"));
  assert.equal(sink.ready(), false);
  globalThis.AudioContext = Context;
  window.dispatchEvent(new Event("touchend"));
  assert.ok(sink.ready());
  sink.dispose();
});
