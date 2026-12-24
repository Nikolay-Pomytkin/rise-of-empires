import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

// The script of the game's page (client/index.html), run against a page made
// of stand-ins: who gets Esc while the game is full screen.
const html = readFileSync(new URL("../client/index.html", import.meta.url), "utf8");
const script = html.match(/<script type="module">([\s\S]*?)<\/script>/)[1];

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
  const browser = { page, clock, asked: 0, keepsEsc: false, locked: [], document };
  Object.assign(document, {
    documentElement: page,
    fullscreenEnabled: true,
    fullscreenElement: null,
    exitFullscreen() {
      document.fullscreenElement = null;
      document.dispatchEvent(new Event("fullscreenchange"));
    },
    getElementById: element,
    querySelector: () => element(),
    createElement: () => ({ getContext: () => ({ getExtension: () => null }) }),
  });
  const window = new EventTarget();
  runInNewContext(script, {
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

test("Firefox and Safari are asked for Esc with the full screen, and the page says that it has it", async () => {
  const browser = open({ knows: true });
  await browser.press("pointerdown");
  assert.equal(browser.asked, 1);
  assert.ok(browser.keepsEsc);
  assert.ok(told(browser));
  browser.document.exitFullscreen();
  assert.ok(!told(browser), "outside full screen there is nothing to keep");
});

test("Chrome and Edge lock the keyboard instead", async () => {
  const browser = open({ lock: true });
  await browser.press("pointerdown");
  assert.deepEqual(browser.locked, ["Escape"]);
  assert.ok(told(browser));
  browser.document.exitFullscreen();
  assert.deepEqual(browser.locked, []);
  assert.ok(!told(browser));
});

test("a browser that can do neither is not said to leave Esc to the game", async () => {
  const browser = open();
  await browser.press("pointerdown");
  assert.equal(browser.asked, 1);
  assert.ok(!told(browser));
});

test("Esc pressed twice within a second leaves full screen, two presses further apart don't", async () => {
  const browser = open({ knows: true });
  await browser.press("pointerdown");
  await browser.press("keydown", "Escape");
  browser.clock.now = 1500;
  await browser.press("keydown", "Escape");
  assert.ok(browser.document.fullscreenElement);
  browser.clock.now = 2000;
  await browser.press("keydown", "Escape");
  assert.equal(browser.document.fullscreenElement, null);
});
