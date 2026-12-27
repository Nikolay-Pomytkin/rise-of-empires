// Keep the browser's autoplay handshake in a real input handler. Bevy owns
// fetching, cue selection and the mix. This sink only decodes and plays bytes.
const gestures = ["pointerdown", "touchend", "keydown"];

export class Sink {
  constructor() {
    this.clips = new Map();
    this.voices = new Set();
    this.interrupted = false;
    this.unlock = () => {
      if (document.hidden) return;
      try {
        this.ctx ??= new AudioContext();
        this.resume();
      } catch {
        // No device or context available. The game can still run silently.
      }
    };
    this.visibility = () => {
      if (!this.ctx) return;
      if (!document.hidden) {
        this.resume();
        return;
      }
      // Don't replay footsteps or old alerts when the player comes back.
      this.interrupted = true;
      for (const voice of this.voices) {
        if (voice.transient) voice.cancel();
      }
      // A quick tab switch can finish suspending after the visibility event.
      this.ctx.suspend().then(() => this.resume()).catch(() => {});
    };
    for (const event of gestures) window.addEventListener(event, this.unlock, { capture: true });
    document.addEventListener("visibilitychange", this.visibility);
  }

  resume() {
    if (this.ctx && !document.hidden && this.ctx.state !== "running") {
      // A browser may require another user gesture before it will resume.
      this.ctx.resume().catch(() => {});
    }
  }

  ready() {
    return !document.hidden && this.ctx?.state === "running";
  }

  // The tab can hide and return between two frames. Let the mixer discard
  // its waiting news even if the context has already resumed.
  readyForFrame() {
    const interrupted = this.interrupted;
    this.interrupted = false;
    return !interrupted && this.ready();
  }

  prepare(key, bytes) {
    if (this.clips.has(key)) return;
    const clip = {};
    this.clips.set(key, clip);
    // The slice into Wasm memory expires on return. decodeAudioData detaches
    // its input. A forgotten clip can finish decoding without re-entering the map.
    this.ctx.decodeAudioData(new Uint8Array(bytes).buffer)
      .then(buffer => { clip.buffer = buffer; })
      .catch(() => { console.warn("Could not decode audio clip", key); });
  }

  forget(key) {
    this.clips.delete(key);
  }

  play(key, volume, pan, speed) {
    const buffer = this.clips.get(key)?.buffer;
    if (!this.ready() || !buffer) return;
    const voice = new Voice(this, buffer, volume, pan, speed);
    // The battle bed and skirmish accents expire on hide, even in stereo.
    voice.transient ||= key === "ranks" || key.startsWith("skirmish_");
    this.voices.add(voice);
    return voice;
  }

  dispose() {
    for (const event of gestures) window.removeEventListener(event, this.unlock, { capture: true });
    document.removeEventListener("visibilitychange", this.visibility);
    for (const voice of this.voices) voice.cancel();
    this.clips.clear();
    this.ctx?.close().catch(() => {});
    this.ctx = null;
  }
}

class Voice {
  constructor(sink, buffer, volume, pan, speed) {
    this.sink = sink;
    const ctx = sink.ctx;
    this.source = ctx.createBufferSource();
    this.source.buffer = buffer;
    this.source.playbackRate.value = speed;
    this.gain = ctx.createGain();
    this.gain.gain.value = volume;
    this.source.connect(this.gain);
    this.transient = buffer.numberOfChannels === 1;
    if (this.transient && ctx.createStereoPanner) {
      this.panner = ctx.createStereoPanner();
      this.panner.pan.value = pan;
      this.gain.connect(this.panner);
      this.panner.connect(ctx.destination);
    } else {
      this.gain.connect(ctx.destination);
    }
    this.source.onended = () => this.release();
    this.source.start();
  }

  finished() {
    return !this.sink.voices.has(this);
  }

  set_volume(volume) {
    if (this.volume === volume) return;
    this.volume = volume;
    this.gain.gain.setTargetAtTime(volume, this.sink.ctx.currentTime, 0.008);
  }

  release() {
    this.sink.voices.delete(this);
    this.source.onended = null;
    this.source.disconnect();
    this.gain.disconnect();
    this.panner?.disconnect();
  }

  cancel() {
    if (this.finished()) return;
    this.source.stop();
    this.release();
  }
}
