// Unpacks pictures beside the page, whose one thread runs the game. This file
// is both ends of it: the game hands its pictures to `Helpers`, and each
// helper is a worker that runs this same file with the game's module in it.

// A core is left to the game. More than three helpers would have to wait for
// it to take in what they unpack.
const HELPERS = Math.min(3, Math.max(1, (navigator.hardwareConcurrency || 2) - 1));
// Pictures handed out for each that the game hasn't taken in yet, so that none
// runs out of work while the page is busy. More only fill the memory.
const EACH = 4;
// Each takes some 50 MB, so in a match, one that has had nothing to do for this
// long goes. A picture that comes now and then can wait for it to start again.
const IDLE_MS = 5_000;
// A picture takes 20 ms, several times that on a slow computer. If none comes
// back for this long, none will, and the game does without helpers.
const SILENT_MS = 10_000;

export class Helpers {
  // `game` is the address of the game's script, `module` its WebAssembly.
  constructor(game, module) {
    this.start = { game, module };
    this.helpers = [];
    this.waiting = [];
    this.out = 0;
    this.playing = false;
    this.broken = false;
  }

  // Whether a match goes on. Until one does, the helpers stay: it opens with
  // hundreds of pictures, and a slow computer takes half a second to start them.
  play(on) {
    this.playing = on;
    for (const helper of this.helpers) this.watch(helper);
  }

  // Resolves to a picture, or to nothing if the game has to unpack it itself.
  unpack(file, kind, srgb, covered) {
    return new Promise(done => {
      if (this.broken) return done();
      this.waiting.push({ order: { file, kind, srgb, covered }, done });
      this.handOut();
    });
  }

  // The game has taken in a picture that it got, and is done with its pixels.
  taken(pixels) {
    // Free them at once. Otherwise they stay until the browser next clears
    // up, as they do in one that doesn't know this yet.
    pixels.buffer.transfer?.(0);
    this.out -= 1;
    this.handOut();
  }

  handOut() {
    if (this.broken) return;
    try {
      while (this.waiting.length && this.out < HELPERS * EACH) {
        const helper = this.leastBusy();
        const { order, done } = this.waiting.shift();
        helper.jobs.push(done);
        this.out += 1;
        helper.tell({ order }, [order.file.buffer]);
        this.watch(helper);
      }
    } catch (error) {
      this.giveUp(error);
    }
  }

  leastBusy() {
    const idle = this.helpers.find(({ jobs }) => !jobs.length);
    if (idle) return idle;
    if (this.helpers.length === HELPERS) {
      return this.helpers.reduce((a, b) => (b.jobs.length < a.jobs.length ? b : a));
    }
    // It answers one picture after another, in the order it got them.
    const helper = {
      worker: new Worker(import.meta.url, { type: "module", name: "pictures" }),
      jobs: [],
      // What it is told before it listens is lost in Safari, so that waits
      // until it says that it does.
      early: [],
      tell(...message) {
        if (this.early) this.early.push(message);
        else this.worker.postMessage(...message);
      },
    };
    this.helpers.push(helper);
    helper.worker.onmessage = ({ data: { ready, picture, broken } }) => {
      if (broken) return this.giveUp(broken);
      if (ready) return this.listens(helper);
      if (!picture) this.out -= 1;
      helper.jobs.shift()(picture);
      this.watch(helper);
      this.handOut();
    };
    helper.worker.onerror = ({ message }) => this.giveUp(message ?? "no helper starts");
    helper.tell({ start: this.start });
    return helper;
  }

  listens(helper) {
    const early = helper.early;
    helper.early = null;
    try {
      for (const message of early) helper.tell(...message);
    } catch (error) {
      this.giveUp(error);
    }
  }

  watch(helper) {
    const later = (then, ms) => {
      helper.timer = setTimeout(then, ms);
    };
    clearTimeout(helper.timer);
    if (helper.jobs.length) {
      // A computer that wakes up hears of the time that has passed before it
      // hears from the helper. So listen for another second.
      later(() => later(() => this.giveUp("no answer"), 1000), SILENT_MS);
    } else if (this.playing) {
      later(() => this.dismiss(helper), IDLE_MS);
    }
  }

  dismiss(helper) {
    clearTimeout(helper.timer);
    helper.worker.terminate();
    this.helpers = this.helpers.filter(other => other !== helper);
  }

  giveUp(why) {
    if (this.broken) return;
    console.warn(`The game unpacks its pictures itself: ${why}`);
    this.broken = true;
    const left = [
      ...this.helpers.flatMap(({ jobs }) => jobs),
      ...this.waiting.map(({ done }) => done),
    ];
    for (const helper of this.helpers) this.dismiss(helper);
    this.waiting = [];
    for (const done of left) done();
  }
}

if (typeof WorkerGlobalScope !== "undefined") {
  let game;
  const load = async ({ game, module }) => {
    const script = await import(game);
    await script.default({ module_or_path: module });
    return script;
  };
  self.onmessage = async ({ data: { start, order } }) => {
    try {
      if (start) {
        await (game = load(start));
        return;
      }
      const { file, kind, srgb, covered } = order;
      const picture = (await game).unpack_picture(file, kind, srgb, covered);
      const buffers = (picture ?? []).flatMap(part => part?.buffer ?? []);
      self.postMessage({ picture }, buffers);
    } catch (error) {
      self.postMessage({ broken: String(error) });
    }
  };
  self.postMessage({ ready: true });
}
