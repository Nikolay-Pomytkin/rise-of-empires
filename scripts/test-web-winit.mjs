import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

const code = readFileSync(new URL("../client/src/web_runner.js", import.meta.url));
const { spawnGame } = await import("data:text/javascript;base64," + code.toString("base64"));

// Winit 0.30.13 web_sys::on_page_transition, as registered by wasm-bindgen.
function transitions(page, show, hide) {
  const wasm = listener => Object.assign(listener, { _wbg_cb_unref() {} });
  page.addEventListener("pageshow", wasm(show));
  page.addEventListener("pagehide", wasm(hide));
}

function send(page, name, persisted) {
  page.dispatchEvent(Object.assign(new Event(name), { persisted }));
}

test("discarding a page inside a Winit event cannot re-enter the runner", () => {
  const page = new EventTarget();
  const lifetime = new AbortController();
  const log = [];
  page.addEventListener("pagehide", e => { if (!e.persisted) log.push("beacon"); });
  spawnGame(() => {
    // A regular JS library registering the same pair is independent.
    page.addEventListener("pageshow", () => {});
    page.addEventListener("pagehide", () => log.push("other"));
    transitions(page, () => {
      log.push("resume");
      send(page, "pagehide", false);
      log.push("returned");
    }, e => log.push(e.persisted ? "suspend" : "re-entered"));
  }, lifetime, page);
  assert.equal(Object.hasOwn(page, "addEventListener"), false);
  page.addEventListener("pagehide", () => log.push("later"));
  send(page, "pagehide", true);
  send(page, "pageshow", true);
  assert.deepEqual(log, [
    "other", "suspend", "later", "resume", "beacon", "other", "later", "returned",
  ]);
});

test("engine shutdown removes the wrapper and leaves independent listeners intact", () => {
  const page = new EventTarget();
  const lifetime = new AbortController();
  const log = [];
  spawnGame(() => {
    transitions(page, () => {}, () => log.push("game"));
    transitions(page, () => {}, () => log.push("other"));
  }, lifetime, page);
  lifetime.abort();
  send(page, "pagehide", true);
  assert.deepEqual(log, ["other"]);
});

test("failed startup restores an existing method and removes the wrapper", () => {
  const page = new EventTarget();
  page.addEventListener = page.addEventListener.bind(page);
  const original = Object.getOwnPropertyDescriptor(page, "addEventListener");
  const lifetime = new AbortController();
  let calls = 0;
  assert.throws(() => spawnGame(() => {
    transitions(page, () => {}, () => calls++);
    throw new Error("startup failed");
  }, lifetime, page), /startup failed/);
  assert.deepEqual(Object.getOwnPropertyDescriptor(page, "addEventListener"), original);
  send(page, "pagehide", true);
  assert.equal(calls, 0);
});

test("a locked down window still starts the game", () => {
  const page = Object.preventExtensions(new EventTarget());
  let starts = 0;
  spawnGame(() => starts++, new AbortController(), page);
  assert.equal(starts, 1);
});

if (process.env.TEST_SITE) {
  test("shipped wasm-bindgen still identifies its closures for the Winit guard", () => {
    const root = process.env.TEST_SITE;
    const html = readFileSync(join(root, "play/index.html"), "utf8");
    const [, entry] = html.match(/import init, \* as bindings from ['"]([^'"]+)['"]/);
    const glue = readFileSync(join(root, entry), "utf8");
    assert.match(glue, /web_runner\.js/);
    assert.match(glue, /\._wbg_cb_unref\s*=/);
  });
}
