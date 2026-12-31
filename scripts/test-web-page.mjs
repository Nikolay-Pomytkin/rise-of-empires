import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

// The script of the game's page (client/index.html), run against a page made
// of stand-ins: when it asks for full screen, who gets Esc then, and what a
// pinch does.
const html = readFileSync(new URL("../client/index.html", import.meta.url), "utf8");
const script = html.match(/<script id="game-page">([\s\S]*?)<\/script>/)[1];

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
    const bubbles = !event.target || event.target === this;
    for (const { hear } of [...all.filter(h => h.first), ...all.filter(h => bubbles && !h.first)]) hear(event);
  }
}

// A browser that `knows` of Esc kept with the full screen (Firefox),
// that has a keyboard `lock` for it (Chrome, Edge), or neither.
function open({ knows = false, lock = false } = {}) {
  const clock = { now: 0 };
  const document = new EventTarget();
  const elements = new Map();
  const element = key => {
    if (!elements.has(key)) {
      const names = new Set();
      elements.set(key, Object.assign(new EventTarget(), {
        classList: { contains: name => names.has(name), add: name => names.add(name), toggle() {} },
        style: { setProperty() {} },
        querySelector: element,
        setAttribute(name, value) { this[name] = value; },
      }));
    }
    return elements.get(key);
  };
  const page = {
    dataset: { gameVersion: "0.17.0" },
    async requestFullscreen(options) {
      browser.asked += 1;
      browser.keepsEsc = knows && options.keyboardLock === "browser";
      document.fullscreenElement = page;
      document.dispatchEvent(new Event("fullscreenchange"));
    },
  };
  const window = new Window();
  const wheel = [];
  const timers = new Set();
  const browser = {
    page, clock, window, wheel, asked: 0, keepsEsc: false, locked: [], document, element, timers,
    get tick() { return [...timers].find(timer => timer.ms === 100)?.tick ?? null; },
  };
  browser.beacons = [];
  browser.canvas = { dispatchEvent: event => wheel.push(event) };
  Object.assign(document, {
    documentElement: page,
    fullscreenEnabled: true,
    fullscreenElement: null,
    exitFullscreen() {
      document.fullscreenElement = null;
      document.dispatchEvent(new Event("fullscreenchange"));
    },
    getElementById: element,
    querySelector: name => name === "canvas" ? browser.canvas : element(name),
    createElement: () => ({ getContext: () => ({ getExtension: () => null }) }),
  });
  runInNewContext(script, {
    WheelEvent: class {
      constructor(type, more) { Object.assign(this, { type }, more); }
    },
    window,
    document,
    console: { ...console, error() {} },
    navigator: {
      keyboard: lock ? { async lock(keys) { browser.locked = [...keys]; }, unlock() { browser.locked = []; } } : undefined,
      sendBeacon(url, body) { browser.beacons.push([url, JSON.parse(body)]); return true; },
    },
    performance: { now: () => clock.now },
    setInterval(tick, ms) {
      const timer = { tick, ms };
      timers.add(timer);
      return timer;
    },
    clearInterval(timer) { timers.delete(timer); },
    setTimeout(tick, ms) {
      const timer = { tick() { if (timers.delete(timer)) tick(); }, ms };
      timers.add(timer);
      return timer;
    },
    clearTimeout(timer) { timers.delete(timer); },
    localStorage: { getItem: () => browser.settings ?? null },
  });
  browser.press = async (type, key, options) => {
    const event = Object.assign(new Event(type, { cancelable: true }), { key, ...options });
    window.dispatchEvent(event);
    await new Promise(setImmediate);
    return event;
  };
  return browser;
}

const told = browser => "escKept" in browser.page.dataset;
const install = "a".repeat(32);
const usageOn = `(share_usage:true,install_id:Some("${install}"))`;
const presenceUrl = 'http://localhost/presence';
const session = 'b'.repeat(16);

test('presence runs on a page timer through blur and background tabs', () => {
  const b = open();
  b.settings = usageOn;
  b.window.dispatchEvent({ type: 'pageshow' });
  assert.deepEqual(b.beacons, []);
  b.window.__riseSetPresence(presenceUrl, install, session, 'single_player');
  b.window.__riseSetPresence(presenceUrl, install, session, 'single_player');
  b.window.dispatchEvent({ type: 'pageshow' });
  b.tick(); // Loader is gone, but the presence timer is independent.
  assert.equal(b.tick, null);
  assert.equal(b.timers.size, 1);
  const [timer] = b.timers;
  assert.equal(timer.ms, 30000);
  b.window.dispatchEvent({ type: 'blur' });
  b.document.hidden = true;
  b.document.dispatchEvent(new Event('visibilitychange'));
  b.clock.now += timer.ms;
  timer.tick();
  b.document.hidden = false;
  b.document.dispatchEvent(new Event('visibilitychange'));
  const [next] = b.timers;
  assert.equal(next.ms, 30000);
  b.clock.now += next.ms;
  next.tick();
  assert.deepEqual(b.beacons, [1, 2, 3].map(seq => [
    presenceUrl, { install, session, platform: 'web', mode: 'single_player', seq, open: true },
  ]));
});

test('mode changes share a sequence, coalesce and keep the idle deadline', () => {
  const b = open();
  b.tick();
  b.settings = usageOn;
  b.window.__riseSetPresence(presenceUrl, install, session, 'menu');
  const pending = () => {
    assert.equal(b.timers.size, 1);
    return [...b.timers][0];
  };
  b.clock.now = 100;
  b.window.__riseSetPresenceMode('tutorial');
  assert.equal(pending().ms, 900);
  b.clock.now = 200;
  b.window.__riseSetPresenceMode('menu');
  assert.equal(pending().ms, 29800);
  b.clock.now = 300;
  b.window.__riseSetPresenceMode('multiplayer');
  b.window.__riseSetPresenceMode('campaign');
  assert.equal(pending().ms, 700);
  b.clock.now = 1000;
  pending().tick();
  const idle = pending();
  b.window.__riseSetPresenceMode('campaign');
  assert.equal(pending(), idle);
  assert.equal(idle.ms, 30000);
  b.clock.now = 5000;
  b.window.__riseSetPresenceMode('replay');
  assert.equal(pending().ms, 0);
  pending().tick();
  b.window.__riseSetPresenceMode('menu');
  const cancelled = pending();
  b.window.dispatchEvent({ type: 'pagehide', persisted: true });
  assert.equal(b.timers.size, 0);
  cancelled.tick();
  b.window.dispatchEvent({ type: 'pageshow', persisted: true });
  assert.equal(pending().ms, 30000);
  assert.deepEqual(b.beacons.map(([, p]) => [p.seq, p.open, p.mode]), [
    [1, true, 'menu'], [2, true, 'campaign'], [3, true, 'replay'],
    [4, false, 'menu'], [5, true, 'menu'],
  ]);
});

test('leaving and restoring a cached page orders presence separately from match progress', () => {
  const b = matchPage();
  b.tick();
  b.window.__riseSetPresence(presenceUrl, install, session);
  b.window.dispatchEvent({ type: 'pagehide', persisted: true });
  assert.equal(b.timers.size, 0);
  b.window.dispatchEvent({ type: 'pageshow', persisted: true });
  assert.equal(b.timers.size, 1);
  b.window.dispatchEvent({ type: 'pagehide', persisted: false });
  b.window.dispatchEvent({ type: 'pagehide', persisted: false });
  assert.equal(b.timers.size, 0);
  assert.deepEqual(b.beacons.map(([, event]) => event.kind ?? [event.seq, event.open]), [
    [1, true], [2, false], [3, true], [4, false], 'match_progress',
  ]);
});

test('a cached page checks for opt-out or a replaced install before reopening', () => {
  for (const settings of [usageOn.replace('true', 'false'), usageOn.replace(install, 'f'.repeat(32))]) {
    const b = open();
    b.tick();
    b.settings = usageOn;
    b.window.__riseSetPresence(presenceUrl, install, session);
    b.window.dispatchEvent({ type: 'pagehide', persisted: true });
    b.settings = settings;
    b.window.dispatchEvent({ type: 'pageshow', persisted: true });
    assert.equal(b.timers.size, 0);
    assert.deepEqual(b.beacons.map(([, event]) => event.open), [true, false]);
  }
});

test('usage opt-out cancels the timer silently, including from another tab', () => {
  for (const source of ['game', 'other tab', 'clear storage']) {
    const b = open();
    b.tick();
    b.settings = usageOn;
    b.window.__riseSetPresence(presenceUrl, install, session);
    b.window.dispatchEvent({ type: 'storage', key: 'rise-rts.settings' });
    assert.equal(b.timers.size, 1);
    b.window.__riseSetPresenceMode('tutorial');
    const [pending] = b.timers;
    if (source === 'game') {
      b.window.__riseSetPresence(null);
    } else {
      b.settings = source === 'other tab' ? usageOn.replace('true', 'false') : null;
      b.window.dispatchEvent({ type: 'storage', key: b.settings ? 'rise-rts.settings' : null });
    }
    pending.tick();
    b.window.__riseSetPresenceMode('campaign');
    assert.equal(b.timers.size, 0);
    b.window.dispatchEvent({ type: 'pagehide', persisted: true });
    b.window.dispatchEvent({ type: 'pageshow', persisted: true });
    assert.equal(b.beacons.length, 1);
    assert.equal(b.timers.size, 0);
    const newInstall = 'd'.repeat(32);
    b.settings = usageOn.replace(install, newInstall);
    b.window.__riseSetPresence(presenceUrl, newInstall, 'e'.repeat(16));
    assert.equal(b.timers.size, 1);
    assert.equal(b.beacons[1][1].install, newInstall);
    assert.equal(b.beacons[1][1].seq, 1);
  }
});

test("an opaque script warning leaves startup and its retry timer running", () => {
  const b = open();
  b.settings = usageOn;
  b.canvas = null;
  for (let i = 0; i < 3; i++) {
    b.window.dispatchEvent({ type: "error", target: b.window, error: null, message: "Script error." });
  }
  assert.equal(b.beacons.length, 1);
  assert.equal(b.beacons[0][1].source, "page");
  assert.equal(b.beacons[0][1].version, "0.17.0");
  b.window.dispatchEvent({ type: "TrunkApplicationStarted" });
  b.canvas = {};
  b.tick();
  assert.equal(b.element("loading").classList.contains("hidden"), true);
  assert.equal(b.element("error-overlay").classList.contains("visible"), false);
});

test("a browser warning without an exception cannot block the first frame", () => {
  const b = open();
  b.settings = usageOn;
  b.canvas = null;
  b.window.dispatchEvent({ type: "error", target: b.window, message: "ResizeObserver loop" });
  b.canvas = {};
  b.tick();
  assert.equal(b.element("loading").classList.contains("hidden"), true);
  assert.equal(b.element("error-overlay").classList.contains("visible"), false);
  assert.deepEqual(b.beacons.map(([, event]) => event.message), ["Browser warning"]);
});

test("a real failure after a warning still stops startup, with private details only on screen", () => {
  const b = open();
  b.settings = usageOn;
  b.canvas = null;
  b.window.dispatchEvent({ type: "error", target: b.window, message: "Script error." });
  const message = "Could not load https://example.invalid/private";
  b.window.dispatchEvent({ type: "TrunkApplicationStartupFailed", detail: { error: Error(message) } });
  assert.equal(b.element("error-message").textContent, message);
  assert.equal(b.tick, null);
  assert.deepEqual(b.beacons.map(([, event]) => event.source), ["page", "load"]);
  assert.equal(b.beacons[1][1].version, "0.17.0");
  assert.equal(b.beacons[1][1].message, "Game initialization failed");
  assert.doesNotMatch(JSON.stringify(b.beacons), /private/);
});

test("extensions are identified only by the filename or first stack frame", () => {
  const b = matchPage();
  const message = "TypeError: Cannot read properties of undefined (reading 'M_ID')";
  b.window.dispatchEvent({ type: "error", target: b.window, filename: "chrome-extension://private/a.js", error: Error(message) });
  for (const stack of [
    message + "\n    at Y (chrome-extension://private/a.js:1:2)",
    "    at chrome-extension://private/b.js:1:2",
    "fn@moz-extension://private/a.js:1:2",
    "@safari-web-extension://private/a.js:1:2",
  ]) {
    b.window.dispatchEvent({ type: "unhandledrejection", reason: { stack } });
  }
  assert.deepEqual(b.beacons, []);
  assert.equal(b.element("error-overlay").classList.contains("visible"), false);
  const stack = "    at game (https://example.invalid/game.js:1:2)\n    at chrome-extension://private/a.js:3:4";
  b.window.dispatchEvent({ type: "unhandledrejection", reason: { stack } });
  b.window.dispatchEvent({ type: "error", target: b.window, message, error: Error(message) });
  assert.deepEqual(b.beacons.map(([, event]) => event.source), ["page", "fatal"]);
  assert.doesNotMatch(JSON.stringify(b.beacons), /M_ID|private|example\.invalid/);
});

test("a burst of warnings cannot hide a later fatal error in the menu", () => {
  const b = matchPage();
  b.window.__riseTelemetryUnload = null;
  for (let i = 0; i < 3; i++) {
    b.window.dispatchEvent({ type: "error", target: b.window, message: "Script error." });
    b.window.dispatchEvent({ type: "error", target: b.window, message: "ResizeObserver loop" });
    b.window.dispatchEvent({ type: "unhandledrejection", reason: "private" });
  }
  b.fail();
  b.fail();
  assert.deepEqual(b.beacons.map(([, event]) => event.source), ["page", "page", "page", "fatal"]);
  assert.ok(b.beacons.every(([, event]) => event.version === "0.17.0" && event.number === undefined));
  assert.doesNotMatch(JSON.stringify(b.beacons), /private/);
});

test("a fallback during teardown cannot be mistaken for a match crash", () => {
  for (const panic of [true, false]) {
    const b = matchPage();
    b.window.dispatchEvent({ type: 'pagehide', persisted: false });
    assert.equal(b.beacons.shift()[1].kind, 'match_progress');
    if (panic) b.window.__risePanic = { message: "private", reported: false };
    b.fail();
    const [, event] = b.beacons[0];
    assert.equal(event.source, "teardown");
    assert.equal(event.message, panic ? "Rust panic" : "The game stopped");
    assert.equal(event.number, undefined);
    assert.equal(event.session, "0".repeat(16));
  }
});

test("startup warnings respect opt-out and unstamped local builds don't default to production", () => {
  const b = open();
  b.settings = usageOn.replace("true", "false");
  b.window.dispatchEvent({ type: "error", target: b.window, message: "Script error." });
  delete b.page.dataset.gameVersion;
  b.settings = usageOn;
  b.window.dispatchEvent({ type: "TrunkApplicationStartupFailed" });
  assert.deepEqual(b.beacons, []);
});

test("a full download can still be retrying a damaged part", () => {
  const b = open();
  b.canvas = null;
  b.window.gameDownload = { received: 8, total: 8, verified: false };
  b.tick();
  assert.match(b.element("loading-text").textContent, /Checking/);
  assert.equal(b.element(".progress")["aria-valuenow"], "99");
  b.clock.now = 20_000;
  b.window.gameDownload.verified = true;
  b.tick();
  assert.equal(b.element(".progress")["aria-valuenow"], "100");
  assert.equal(b.element("retry-start").hidden, true);
});

test("a slow launch can be retried or left to finish, with no interruption after startup", () => {
  const b = open();
  b.canvas = null;
  b.window.gameDownload = { received: 8, total: 8, verified: true };
  b.window.wasmBindings = {};
  b.tick();
  b.window.dispatchEvent({ type: "TrunkApplicationStarted" });
  b.tick();
  assert.match(b.element("loading-text").textContent, /graphics/i);
  b.clock.now = 25_000;
  b.tick();
  assert.equal(b.element("retry-start").hidden, false);
  assert.equal(b.element("error-overlay").classList.contains("visible"), false);
  b.canvas = {};
  b.tick();
  assert.equal(b.element("retry-start").hidden, true);
  assert.equal(b.element("loading").classList.contains("hidden"), true);
  assert.equal(b.tick, null);
});

test("the page catches a missing game module even if Trunk's initializer never ran", () => {
  const b = open();
  b.canvas = null;
  const target = { tagName: "SCRIPT", type: "module", textContent: "TrunkApplicationStarted" };
  b.window.dispatchEvent({ type: "error", target });
  assert.match(b.element("error-message").textContent, /game script/i);
  assert.equal(b.element("error-overlay").classList.contains("visible"), true);
});

test("a slow game script shows its own stage and a failed start can be reloaded", () => {
  const b = open();
  b.canvas = null;
  b.window.gameDownload = { received: 8, total: 8, verified: true };
  b.tick();
  assert.match(b.element("loading-text").textContent, /scripts/);
  b.window.wasmBindings = {};
  b.tick();
  assert.match(b.element("loading-text").textContent, /Starting the game/);
  b.window.dispatchEvent({ type: "TrunkApplicationStartupFailed", detail: { error: Error("bad wasm") } });
  assert.equal(b.element("error-message").textContent, "bad wasm");
  assert.equal(b.element("error-overlay").classList.contains("visible"), true);
  assert.equal(b.tick, null);
});

test("a startup failure preserves the more specific part error", () => {
  const b = open();
  b.settings = usageOn;
  b.window.dispatchEvent({ type: "game-download-error", detail: "Could not load game part 3/4" });
  b.window.dispatchEvent({ type: "TrunkApplicationStartupFailed", detail: { error: Error("bad wasm") } });
  assert.equal(b.element("error-message").textContent, "Could not load game part 3/4");
  assert.deepEqual(b.beacons.map(([, event]) => event.message), ["Game download failed"]);
});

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

test("fullscreen defaults on for the first eligible gesture, even if initially unavailable", async () => {
  const b = open();
  b.document.fullscreenEnabled = false;
  await b.press("pointerup");
  assert.equal(b.asked, 0);
  b.document.fullscreenEnabled = true;
  await b.press("focus");
  await b.press("keydown", "Alt");
  assert.equal(b.asked, 0);
  await b.press("keydown", "Enter");
  assert.equal(b.document.fullscreenElement, b.page);
  await b.press("keydown", "F11");
  await b.press("pointerup");
  assert.equal(b.document.fullscreenElement, null, "a normal click shouldn't undo F11");
});

test("after the browser drops full screen, only a deliberate request restores it", async () => {
  const b = open({ lock: true });
  await b.press("pointerup");
  b.document.exitFullscreen();
  await b.press("focus");
  await b.press("pointerup");
  await b.press("keydown", "a");
  assert.equal(b.asked, 1);
  // The corner button and Graphics both ask for a specific state.
  const request = detail => b.window.dispatchEvent({ type: "game-fullscreen", detail });
  request(true);
  await new Promise(setImmediate);
  assert.equal(b.document.fullscreenElement, b.page);
  assert.deepEqual(b.locked, ["Escape"]);
  request(true);
  assert.equal(b.asked, 2);
  request(false);
  await new Promise(setImmediate);
  assert.equal(b.document.fullscreenElement, null);
  assert.deepEqual(b.locked, []);
  await b.press("pointerup");
  assert.equal(b.asked, 2);
});

test("F11 is one toggle even as the first key, and works again after leaving", async () => {
  const b = open({ knows: true });
  assert.ok((await b.press("keydown", "F11")).defaultPrevented);
  assert.equal(b.asked, 1);
  await b.press("keydown", "F11", { repeat: true });
  await b.press("keydown", "F11", { ctrlKey: true });
  assert.equal(b.document.fullscreenElement, b.page);
  await b.press("keydown", "F11");
  assert.equal(b.document.fullscreenElement, null);
  await b.press("pointerup");
  assert.equal(b.asked, 1);
  await b.press("keydown", "F11");
  assert.equal(b.asked, 2);
  assert.ok(told(b));
  await b.press("keydown", "Escape");
  await b.press("keydown", "Escape");
  assert.equal(b.document.fullscreenElement, null);
});

test("a denied initial gesture retries, a denied return waits for another request", async () => {
  const b = open();
  const enter = b.page.requestFullscreen;
  const deny = async () => { throw new Error("Denied"); };
  b.page.requestFullscreen = deny;
  await b.press("pointerup");
  b.page.requestFullscreen = enter;
  await b.press("pointerup");
  assert.equal(b.asked, 1);
  b.document.exitFullscreen();
  b.page.requestFullscreen = deny;
  await b.press("keydown", "F11");
  b.page.requestFullscreen = enter;
  await b.press("pointerup");
  assert.equal(b.asked, 1);
  await b.press("keydown", "F11");
  assert.equal(b.asked, 2);
});

test("a page without fullscreen support leaves F11 to the browser", async () => {
  const b = open();
  b.document.fullscreenEnabled = false;
  assert.equal((await b.press("keydown", "F11")).defaultPrevented, false);
  b.window.dispatchEvent({ type: "game-fullscreen", detail: true });
  assert.equal(b.asked, 0);
});

test("the first click on the corner cannot start a second pending request", async () => {
  const b = open();
  const enter = b.page.requestFullscreen;
  let calls = 0;
  let finish;
  b.page.requestFullscreen = async options => {
    calls++;
    await new Promise(resolve => { finish = resolve; });
    return enter(options);
  };
  await b.press("pointerup");
  b.window.dispatchEvent({ type: "game-fullscreen", detail: true });
  assert.equal(calls, 1);
  finish();
  await new Promise(setImmediate);
  assert.equal(b.document.fullscreenElement, b.page);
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

test("Firefox is asked for Esc with the full screen, and the page says that it has it", async () => {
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


function matchPage() {
  const b = open();
  b.settings = usageOn;
  const url = 'http://localhost/events';
  b.window.__riseTelemetryUrl = url;
  b.window.__riseTelemetryUnload = {
    url,
    body: JSON.stringify({
      kind: 'match_progress', install, session: '1'.repeat(16), number: 4, version: '0.16.0',
    }),
  };
  b.element('loading').classList.add('hidden');
  b.fail = () => b.window.dispatchEvent({
    type: 'error', target: b.window, error: Error('private details'), message: 'private details',
  });
  return b;
}

test('hiding a page is never a match end, including a resumable pagehide', () => {
  const b = matchPage();
  b.window.dispatchEvent({ type: 'pagehide', persisted: true });
  assert.equal(b.window.__riseUnloading, false);
  b.window.dispatchEvent({ type: 'pageshow' });
  assert.equal(b.window.__riseUnloading, false);
  assert.deepEqual(b.beacons, []);
  b.window.dispatchEvent({ type: 'pagehide' });
  b.window.dispatchEvent({ type: 'pagehide' });
  assert.deepEqual(b.beacons.map(([, event]) => event.kind), ['match_progress']);
});

test('only the first fatal error carries an active match and no error payload', () => {
  const b = matchPage();
  b.fail();
  b.fail();
  assert.equal(b.beacons.length, 1);
  const [url, event] = b.beacons[0];
  assert.equal(url, 'http://localhost/events');
  assert.equal(event.source, 'fatal');
  assert.equal(event.number, 4);
  assert.equal(event.session, '1'.repeat(16));
  assert.equal(event.version, '0.16.0');
  assert.doesNotMatch(JSON.stringify(event), /private details/);
  const rust = matchPage();
  rust.window.__risePanic = { message: 'local only', reported: true };
  rust.fail();
  assert.deepEqual(rust.beacons, []);
  const minor = matchPage();
  minor.window.dispatchEvent({ type: 'unhandledrejection', reason: 'clipboard' });
  assert.equal(minor.beacons[0][1].source, 'page');
  assert.equal(minor.beacons[0][1].number, undefined);
  for (let i = 0; i < 4; i++) minor.window.dispatchEvent({ type: 'unhandledrejection', reason: 'clipboard' });
  minor.fail();
  assert.deepEqual(minor.beacons.map(([, event]) => event.source), ['page', 'fatal']);
  const menu = matchPage();
  menu.window.__riseTelemetryUnload = null;
  menu.fail();
  assert.equal(menu.beacons[0][1].number, undefined);
});

test('opting out suppresses both fallback and pagehide even with stale storage or a stale sample', () => {
  for (const stored of [true, false]) {
    const b = matchPage();
    if (stored) b.settings = b.settings.replace('true', 'false');
    else b.window.__riseTelemetryUrl = null;
    b.fail();
    b.window.dispatchEvent({ type: 'pagehide' });
    assert.deepEqual(b.beacons, []);
  }
});

test('an interrupted tutorial only offers the lesson when the rescue succeeded', () => {
  for (const detail of ['tutorial', 'conquest', false, true]) {
    const b = matchPage();
    b.window.dispatchEvent({ type: 'game-graphics-lost', detail });
    const text = b.element('error-message').textContent;
    assert.equal(text.includes('Rescued tutorial'), detail === 'tutorial');
    assert.equal(text.includes('Rescued match'), detail === true);
    assert.equal(text.includes('Continue under Conquest'), detail === 'conquest');
    if (!detail) assert.doesNotMatch(text, /saved/i);
  }
});
