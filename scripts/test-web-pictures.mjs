import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { afterEach, test } from "node:test";

// The browser gets an ES module through wasm-bindgen. Load it as ESM even
// under Node 20 with no package.json.
const code = readFileSync(new URL("../client/src/render/pictures/helpers.js", import.meta.url));
const script = "data:text/javascript;base64," + code.toString("base64");
Object.defineProperty(globalThis, "navigator", {
  value: { hardwareConcurrency: 4 },
  configurable: true,
});
const { Helpers } = await import(script);

/** A worker that answers when a test tells it to. It listens at once, or, if
 *  it is `slow`, when a test lets it, and hears nothing that is said before. */
class FakeWorker {
  static all = [];
  static slow = false;
  orders = [];
  running = true;
  listening = false;
  constructor(url, options) {
    assert.equal(url, script);
    assert.equal(options.type, "module");
    FakeWorker.all.push(this);
  }
  set onmessage(hears) {
    this.hears = hears;
    if (!FakeWorker.slow) this.listen();
  }
  listen() {
    this.listening = true;
    this.answer({ ready: true });
  }
  postMessage({ start, order }, transferred) {
    if (!this.listening) return;
    if (start) this.start = start;
    if (order) {
      assert.deepEqual(transferred, [order.file.buffer]);
      this.orders.push(order);
    }
  }
  terminate() { this.running = false; }
  answer(data) { this.hears({ data }); }
  unpack() {
    const { file } = this.orders.shift();
    this.answer({ picture: [file[0], 1, file] });
  }
}

function setup(Worker = FakeWorker, slow = false) {
  FakeWorker.all = [];
  FakeWorker.slow = slow;
  globalThis.Worker = Worker;
  const helpers = new Helpers("game.js", "module");
  // What came of each picture, by its number.
  const came = {};
  const ask = number =>
    helpers.unpack(Uint8Array.of(number), "webp", true, false).then(picture => {
      came[number] = picture?.[0] ?? "the game's";
    });
  return { helpers, came, ask };
}
const settle = () => new Promise(resolve => setImmediate(resolve));

const warnings = [];
console.warn = text => warnings.push(text);
afterEach(() => { warnings.length = 0; });

test("each picture comes back to the one who asked for it", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { came, ask } = setup();
  for (let n = 1; n <= 7; n++) ask(n);
  const [a, b, c] = FakeWorker.all;
  assert.equal(FakeWorker.all.length, 3);
  assert.deepEqual(a.start, { game: "game.js", module: "module" });
  assert.deepEqual([a, b, c].map(w => w.orders.length), [3, 2, 2]);
  c.unpack();
  a.unpack();
  a.unpack();
  await settle();
  assert.deepEqual(came, { 3: 3, 1: 1, 4: 4 });
  // The one with least to do gets the next.
  ask(8);
  assert.deepEqual([a, b, c].map(w => w.orders.length), [2, 2, 1]);
  assert.equal(a.orders.at(-1).file[0], 8);
});

// Safari hands a worker what the page has said so far before its script has
// run, and there is nobody yet to hear it.
test("a helper that takes its time to listen misses nothing", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { came, ask } = setup(FakeWorker, true);
  for (let n = 1; n <= 5; n++) ask(n);
  const [a, b, c] = FakeWorker.all;
  assert.deepEqual([a, b, c].map(w => w.orders.length), [0, 0, 0]);
  for (const worker of [a, b, c]) worker.listen();
  assert.deepEqual(a.start, { game: "game.js", module: "module" });
  assert.deepEqual([a, b, c].map(w => w.orders.map(o => o.file[0])), [[1, 4], [2, 5], [3]]);
  a.unpack();
  a.unpack();
  ask(6);
  a.unpack();
  await settle();
  assert.deepEqual(came, { 1: 1, 4: 4, 6: 6 });
  assert.deepEqual(warnings, []);
});

test("no more are unpacked than the game takes in", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { helpers, ask } = setup();
  for (let n = 0; n < 30; n++) ask(n);
  const pixels = new Uint8Array(4);
  const orders = () => FakeWorker.all.reduce((sum, w) => sum + w.orders.length, 0);
  assert.equal(orders(), 12);
  const [first] = FakeWorker.all;
  first.unpack();
  assert.equal(orders(), 11);
  helpers.taken(pixels);
  // Node 20 can't free them.
  assert.equal(pixels.length, ArrayBuffer.prototype.transfer ? 0 : 4);
  assert.equal(orders(), 12);
  // One that is left to the game was never there to be taken in.
  first.orders.shift();
  first.answer({ picture: undefined });
  assert.equal(orders(), 12);
});

test("a picture that a helper can't unpack is left to the game, and only that one", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { came, ask } = setup();
  ask(1);
  const [worker] = FakeWorker.all;
  worker.orders.shift();
  worker.answer({ picture: undefined });
  ask(2);
  worker.unpack();
  await settle();
  assert.deepEqual(came, { 1: "the game's", 2: 2 });
  assert.deepEqual(warnings, []);
});

for (const [what, fail] of [
  ["one breaks", ([a]) => a.answer({ broken: "out of memory" })],
  ["the script can't be loaded", ([a]) => a.onerror({ message: "blocked" })],
]) {
  test(`all of them are left to the game once ${what}`, async t => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const { came, ask } = setup();
    for (let n = 0; n < 30; n++) ask(n);
    fail(FakeWorker.all);
    ask(30);
    await settle();
    assert.equal(Object.values(came).filter(p => p === "the game's").length, 31);
    assert.ok(FakeWorker.all.every(w => !w.running));
    assert.equal(FakeWorker.all.length, 3);
    assert.equal(warnings.length, 1);
  });
}

test("a browser without workers leaves them all to the game", async () => {
  const { came, ask } = setup(class { constructor() { throw new Error("no workers"); } });
  ask(1);
  ask(2);
  await settle();
  assert.deepEqual(came, { 1: "the game's", 2: "the game's" });
  assert.equal(warnings.length, 1);
});

test("the game doesn't wait for ever for a helper that says nothing", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { came, ask } = setup();
  ask(1);
  ask(2);
  const [a, b] = FakeWorker.all;
  // A computer that was asleep: the time is up, and the answers come just after.
  t.mock.timers.tick(10_000);
  a.unpack();
  b.unpack();
  t.mock.timers.tick(1_500);
  assert.ok(a.running && b.running);
  // One goes on answering, the other doesn't.
  ask(3);
  ask(4);
  t.mock.timers.tick(9_000);
  b.unpack();
  t.mock.timers.tick(1_000);
  t.mock.timers.tick(1_000);
  await settle();
  assert.deepEqual(came, { 1: 1, 2: 2, 3: "the game's", 4: 4 });
  assert.equal(warnings.length, 1);
});

test("a helper with nothing to do goes even in the menu, and comes back", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { came, ask } = setup();
  for (let n = 1; n <= 3; n++) ask(n);
  const [first, ...others] = FakeWorker.all;
  for (const worker of FakeWorker.all) worker.unpack();
  // A picture now and then keeps one of them.
  for (let n = 4; n <= 6; n++) {
    t.mock.timers.tick(2_000);
    ask(n);
    first.unpack();
  }
  assert.ok(first.running && others.every(worker => !worker.running));
  t.mock.timers.tick(4_999);
  assert.ok(first.running);
  t.mock.timers.tick(1);
  assert.ok(!first.running);
  ask(7);
  assert.equal(FakeWorker.all.length, 4);
  FakeWorker.all[3].unpack();
  await settle();
  assert.deepEqual(Object.values(came), [1, 2, 3, 4, 5, 6, 7]);
  t.mock.timers.tick(5_000);
  assert.ok(!FakeWorker.all[3].running);
  assert.deepEqual(warnings, []);
});

test("a picture still being unpacked and one waiting for room both come through", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { helpers, came, ask } = setup();
  // The game can have twelve pictures out at once. The last waits.
  for (let n = 1; n <= 13; n++) ask(n);
  const [a, b, c] = FakeWorker.all;
  for (const worker of [a, b]) {
    while (worker.orders.length) worker.unpack();
  }
  t.mock.timers.tick(5_000);
  assert.ok(!a.running && !b.running && c.running);
  while (c.orders.length) c.unpack();
  t.mock.timers.tick(5_000);
  assert.ok(!c.running);
  assert.equal(FakeWorker.all.length, 3);
  helpers.taken(Uint8Array.of(1));
  assert.equal(FakeWorker.all.length, 4);
  const next = FakeWorker.all[3];
  assert.deepEqual(next.start, a.start);
  next.unpack();
  await settle();
  assert.deepEqual(Object.values(came), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]);
  assert.deepEqual(warnings, []);
});

test("a helper runs the game's module, and hands over what it unpacked", async () => {
  const game = `
    let ready = false;
    export default async ({ module_or_path }) => { ready = module_or_path === "module"; };
    export function unpack_picture(file, kind, srgb, covered) {
      if (!ready || file[0] === 0) throw new Error("broken");
      if (file[0] === 1) return undefined;
      return [file[0], 1, Uint8Array.of(kind.length, +srgb), covered ? Uint8Array.of(7) : undefined];
    }`;
  const answers = [];
  globalThis.WorkerGlobalScope = class {};
  globalThis.self = {
    postMessage(data, transferred) {
      assert.ok(self.onmessage, "it listens before it says so");
      answers.push([data, transferred]);
    },
  };
  // Another address, so that it isn't the module from above.
  await import(script + "#worker");
  assert.deepEqual(answers.shift(), [{ ready: true }, undefined]);
  const order = (first, covered) => ({ file: Uint8Array.of(first), kind: "png", srgb: true, covered });
  self.onmessage({ data: { start: { game: "data:text/javascript," + encodeURIComponent(game), module: "module" } } });
  // They may come before the game's module is there.
  await self.onmessage({ data: { order: order(5, true) } });
  await self.onmessage({ data: { order: order(6, false) } });
  await self.onmessage({ data: { order: order(1, false) } });
  await self.onmessage({ data: { order: order(0, false) } });
  const [covered, bare, none, broken] = answers;
  assert.deepEqual(covered[0].picture, [5, 1, Uint8Array.of(3, 1), Uint8Array.of(7)]);
  assert.deepEqual(covered[1], [covered[0].picture[2].buffer, covered[0].picture[3].buffer]);
  assert.deepEqual(bare[1], [bare[0].picture[2].buffer]);
  assert.deepEqual(none, [{ picture: undefined }, []]);
  assert.match(broken[0].broken, /broken/);
});
