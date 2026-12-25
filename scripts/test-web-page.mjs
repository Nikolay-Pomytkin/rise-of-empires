import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

// The script of the game's page (client/index.html), run against a page made
// of stand-ins: when it asks for full screen, who gets Esc then, and what a
// pinch does.
const html = readFileSync(new URL("../client/index.html", import.meta.url), "utf8");
const script = html.match(/<script type="module">([\s\S]*?)<\/script>/)[1];

// The window, where whoever asked for the first say (`true`) hears of
// something before the others, as in a browser.
class Window {
  hearers = [];
  addEventListener(type, hear, first = false) {
    this.hearers.push({ type, hear, first: first === true || first.capture === true });
  }
  removeEventListener(type, hear, first = false) {
    this.hearers = this.hearers.filter(h => !(h.type === type && h.hear === hear && h.first === first));
  }
  dispatchEvent(event) {
    const all = this.hearers.filter(({ type }) => type === event.type);
    for (const { hear } of [...all.filter(h => h.first), ...all.filter(h => !h.first)]) hear(event);
  }
}

// A browser that `knows` of Esc kept with the full screen (Firefox, Safari),
// that has a keyboard `lock` for it (Chrome, Edge), or neither.
function open({ knows = false, lock = false } = {}) {
  const clock = { now: 0 };
  const document = new EventTarget();
  const element = () => Object.assign(new EventTarget(), {
    classList: { contains: () => false, add() {}, toggle() {} },
    style: { setProperty() {} },
    querySelector: element,
    setAttribute() {},
  });
  const page = {
    dataset: {},
    async requestFullscreen(options) {
      browser.asked += 1;
      browser.keepsEsc = knows && options.keyboardLock === "browser";
      document.fullscreenElement = page;
      document.dispatchEvent(new Event("fullscreenchange"));
    },
  };
  const window = new Window();
  const wheel = [];
  const browser = { page, clock, window, wheel, asked: 0, keepsEsc: false, locked: [], document };
  Object.assign(document, {
    documentElement: page,
    fullscreenEnabled: true,
    fullscreenElement: null,
    exitFullscreen() {
      document.fullscreenElement = null;
      document.dispatchEvent(new Event("fullscreenchange"));
    },
    getElementById: element,
    querySelector: name => (name === "canvas" ? { dispatchEvent: event => wheel.push(event) } : element()),
    createElement: () => ({ getContext: () => ({ getExtension: () => null }) }),
  });
  runInNewContext(script, {
    WheelEvent: class {
      constructor(type, more) { Object.assign(this, { type }, more); }
    },
    window,
    document,
    console,
    navigator: lock
      ? { keyboard: { async lock(keys) { browser.locked = [...keys]; }, unlock() { browser.locked = []; } } }
      : {},
    performance: { now: () => clock.now },
    setInterval: () => 0,
    clearInterval() {},
    localStorage: { getItem: () => null },
  });
  browser.press = async (type, key) => {
    window.dispatchEvent(Object.assign(new Event(type), { key }));
    await new Promise(setImmediate);
  };
  return browser;
}

const told = browser => "escKept" in browser.page.dataset;

test("full screen is asked for when the first click is over, so the page stays put under it", async () => {
  const browser = open();
  await browser.press("pointerdown");
  assert.equal(browser.asked, 0);
  await browser.press("pointerup");
  assert.equal(browser.asked, 1);
  browser.document.exitFullscreen();
  await browser.press("pointerup");
  await browser.press("keydown", "a");
  assert.equal(browser.asked, 1, "a player who left it stays out");
});

test("the sound hears of the first key before full screen uses it up", async () => {
  const browser = open();
  const order = [];
  const { requestFullscreen } = browser.page;
  browser.page.requestFullscreen = options => {
    order.push("full screen");
    return requestFullscreen(options);
  };
  // As client/src/sound/web.js does, and later than the page.
  browser.window.addEventListener("keydown", () => order.push("sound"), { capture: true });
  await browser.press("keydown", "Shift");
  await browser.press("keydown", "Enter");
  assert.deepEqual(order, ["sound", "sound", "full screen"]);
});

test("a pinch in Safari turns the wheel over the map instead of enlarging the page", () => {
  const browser = open();
  const pinch = (type, scale) => {
    const event = { type, scale, clientX: 5, clientY: 6, kept: false, preventDefault() { this.kept = true; } };
    browser.window.dispatchEvent(event);
    assert.ok(event.kept, type);
  };
  for (let twice = 0; twice < 2; twice++) {
    pinch("gesturestart", 1);
    for (const scale of [1.5, 2, 1]) pinch("gesturechange", scale);
    pinch("gestureend", 1);
  }
  const turns = browser.wheel.map(event => Math.round(event.deltaY));
  assert.deepEqual(turns, [-41, -29, 69, -41, -29, 69]);
  assert.ok(browser.wheel.every(event => event.type === "wheel" && event.ctrlKey && event.clientX === 5 && event.clientY === 6));
});

test("Firefox and Safari are asked for Esc with the full screen, and the page says that it has it", async () => {
  const browser = open({ knows: true });
  await browser.press("pointerup");
  assert.equal(browser.asked, 1);
  assert.ok(browser.keepsEsc);
  assert.ok(told(browser));
  browser.document.exitFullscreen();
  assert.ok(!told(browser), "outside full screen there is nothing to keep");
});

test("Chrome and Edge lock the keyboard instead", async () => {
  const browser = open({ lock: true });
  await browser.press("pointerup");
  assert.deepEqual(browser.locked, ["Escape"]);
  assert.ok(told(browser));
  browser.document.exitFullscreen();
  assert.deepEqual(browser.locked, []);
  assert.ok(!told(browser));
});

test("a browser that can do neither is not said to leave Esc to the game", async () => {
  const browser = open();
  await browser.press("pointerup");
  assert.equal(browser.asked, 1);
  assert.ok(!told(browser));
});

test("Esc pressed twice within a second leaves full screen, two presses further apart don't", async () => {
  const browser = open({ knows: true });
  await browser.press("pointerup");
  await browser.press("keydown", "Escape");
  browser.clock.now = 1500;
  await browser.press("keydown", "Escape");
  assert.ok(browser.document.fullscreenElement);
  browser.clock.now = 2000;
  await browser.press("keydown", "Escape");
  assert.equal(browser.document.fullscreenElement, null);
});
