import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { brotliDecompressSync } from "node:zlib";
import { onRequestGet } from "../functions/play/[file].js";
import { checkSite, downloadGame, formatReport, packageWasm, pressWasm, stampGameVersion } from "./package-wasm.mjs";

const MiB = 1024 * 1024;
const name = "client-123abc_bg.wasm";
const page = `<link rel="modulepreload" href="/play/client-123abc.js">
<link rel="preload" href="/play/${name}" integrity="sha384-old">
<script type="module">const wasm = await init({module_or_path:'/play/${name}'});
dispatchEvent(new CustomEvent("TrunkApplicationStarted",{detail:{wasm}}));</script>`;

// Trunk 0.22 injects this shape (spaces, crossorigin, as=fetch, and the
// wasm-bindgen object initializer). The packager must keep the import and
// the TrunkApplicationStarted boot event.
const trunkPage = `<link rel="modulepreload" href="/play/client-123abc.js" crossorigin="anonymous" integrity="sha384-js"><link rel="preload" href="/play/${name}" crossorigin="anonymous" integrity="sha384-old" as="fetch" type="application/wasm"></head>
<script type="module">
import init, * as bindings from '/play/client-123abc.js';
const wasm = await init({ module_or_path: '/play/${name}' });

window.wasmBindings = bindings;

dispatchEvent(new CustomEvent("TrunkApplicationStarted", {detail: {wasm}}));

</script>`;

function fixture(t, size, html = page) {
  const root = mkdtempSync(join(tmpdir(), "roe-wasm-"));
  t.after(() => rmSync(root, { recursive: true }));
  mkdirSync(join(root, "play"));
  const bytes = Buffer.alloc(size);
  bytes.write("0061736d01000000", "hex");
  for (let i = MiB; i < size; i += MiB) bytes[i] = i / MiB;
  writeFileSync(join(root, "play", name), bytes);
  writeFileSync(join(root, "play/index.html"), html);
  return { root, bytes };
}

function integrityOf(bytes) {
  return `sha256-${createHash("sha256").update(bytes).digest("base64")}`;
}

function reassemble(root) {
  const html = readFileSync(join(root, "play/index.html"), "utf8");
  const matched = html.match(/<script>\(function downloadGame\(parts[\s\S]*?\}\)\((\[.*?\])\);<\/script>/);
  assert.ok(matched, "split page must inline downloadGame(parts)");
  // A plain script runs before any module script, wherever the two stand.
  assert.match(html, /<script type="module">(?:(?!<\/script>)[\s\S])*gameDownload\.response/, "the download starts before the game asks for it");
  const parts = JSON.parse(matched[1]);
  assert.equal(readdirSync(join(root, "play")).filter(f => f.endsWith(".wasm")).length, parts.length);
  assert.ok(html.includes("TrunkApplicationStarted"));
  assert.match(html, /game-download-error/);
  return Buffer.concat(parts.map(({ url, integrity, size }) => {
    const bytes = readFileSync(join(root, url));
    assert.equal(size, bytes.length);
    const digest = createHash("sha256").update(bytes).digest();
    assert.equal(integrity, `sha256-${digest.toString("base64")}`);
    assert.ok(url.includes(digest.toString("hex").slice(0, 16)), url);
    return bytes;
  }));
}

test("the page knows its version before any game code loads", t => {
  const { root } = fixture(t, 8, '<html lang="en">' + page + '</html>');
  stampGameVersion(root);
  const html = readFileSync(join(root, "play/index.html"), "utf8");
  assert.match(html, /^<html data-game-version="\d+\.\d+\.\d+" lang="en">/);
});

test("exactly 25 MiB keeps Trunk's page and module unchanged", t => {
  const { root, bytes } = fixture(t, 25 * MiB);
  packageWasm(root);
  assert.equal(readFileSync(join(root, "play/index.html"), "utf8"), page);
  assert.ok(readFileSync(join(root, "play", name)).equals(bytes));
});

test("one byte over the cap splits automatically and replaces only WASM references", t => {
  const { root, bytes } = fixture(t, 25 * MiB + 1);
  packageWasm(root);
  const html = readFileSync(join(root, "play/index.html"), "utf8");
  assert.ok(!html.includes(name) && !html.includes("sha384-old"));
  assert.ok(html.includes("/play/client-123abc.js"));
  assert.ok(reassemble(root).equals(bytes));
});

test("Trunk 0.22 initializer keeps the import and boot event when split", t => {
  const { root, bytes } = fixture(t, 2 * MiB, trunkPage);
  packageWasm(root, 1);
  const html = readFileSync(join(root, "play/index.html"), "utf8");
  assert.ok(html.includes("import init, * as bindings from '/play/client-123abc.js'"));
  assert.ok(html.includes("window.wasmBindings = bindings"));
  assert.ok(!html.includes(name) && !html.includes("sha384-old"));
  assert.ok(reassemble(root).equals(bytes));
});

// A browser can keep any of these URLs from the previous deployment. The
// picture worker uses import.meta.url, so the import itself must move too.
function checkScripts(root, html, cache = new Map()) {
  const files = new Map();
  for (const [tag] of html.matchAll(/<link\b[^>]*rel="modulepreload"[^>]*>/g)) {
    const [, url] = tag.match(/href="([^"]+)"/);
    const bytes = cache.get(url) ?? readFileSync(join(root, url));
    cache.set(url, bytes);
    const sri = "sha384-" + createHash("sha384").update(bytes).digest("base64");
    assert.ok(tag.includes(`integrity="${sri}"`), `stale or invalid module at ${url}`);
    files.set(url, bytes.toString());
  }
  const [, entry] = html.match(/import init, \* as bindings from ['"]([^'"]+)['"]/);
  assert.ok(files.has(entry), "entry point and preload must agree");
  const helpers = [...files.get(entry).matchAll(/from\s*['"](\.\/snippets\/[^'"]+)['"]/g)];
  assert.ok(helpers.length > 0);
  for (const [, relative] of helpers) {
    const path = new URL(relative, "https://game.test" + entry).pathname;
    assert.ok(files.has(path), `missing preload for ${path}`);
  }
  return [...files.keys()].sort();
}

test("a cached script from an earlier release cannot block an updated picture worker", t => {
  const cache = new Map();
  const worker = "snippets/client-abc/src/render/pictures/helpers.js";
  const glue = `import { Helpers } from './${worker}';`;
  const sri = text => "sha384-" + createHash("sha384").update(text).digest("base64");
  function publish(version, split) {
    const helper = `export const Helpers = ${version};`;
    const preload = `<link rel="modulepreload" href="/play/${worker}" integrity="${sri(helper)}">`;
    const { root } = fixture(t, split ? 2 * MiB : 8, preload + trunkPage.replace("sha384-js", sri(glue)));
    mkdirSync(join(root, "play/snippets/client-abc/src/render/pictures"), { recursive: true });
    writeFileSync(join(root, "play", worker), helper);
    writeFileSync(join(root, "play/client-123abc.js"), glue);
    packageWasm(root, 1);
    const html = readFileSync(join(root, "play/index.html"), "utf8");
    return checkScripts(root, html, cache);
  }
  const first = publish(1, false);
  const second = publish(2, true);
  assert.ok(second.every(path => !first.includes(path)));
  assert.deepEqual(publish(2, false), second, "identical scripts retain their URLs");
});

test("rejects unexpected templates and bad sizes without deleting the input", t => {
  const { root, bytes } = fixture(t, 2 * MiB, page.replace("module_or_path", "unknown"));
  for (const size of ["", "0", "1.1", "bad", "26"]) {
    assert.throws(() => packageWasm(root, size), /WASM_PART_MIB/);
  }
  assert.throws(() => packageWasm(root, 1), /Unexpected Trunk/);
  assert.ok(readFileSync(join(root, "play", name)).equals(bytes));
});

test("oversized non-WASM assets fail the same site check", t => {
  const { root } = fixture(t, 8);
  writeFileSync(join(root, "play/other.png"), Buffer.alloc(25 * MiB + 1));
  assert.throws(() => packageWasm(root), /other.png/);
});

test("report separates disk usage from the player's download", t => {
  const { root } = fixture(t, 8);
  mkdirSync(join(root, "play/assets"));
  writeFileSync(join(root, "play/assets/a.png"), Buffer.alloc(1024));
  const result = packageWasm(root);
  const text = formatReport(root, result);
  assert.match(text, /Bevy wasm artifact:/);
  assert.match(text, /A match fetches the files it needs/);
  assert.match(text, /including the landing page and wiki/);
  assert.match(text, /400 MB.*compressed bundle.*all assets.*cold start.*full match/);
  assert.match(text, /25 MiB/);
  assert.match(text, /Play assets on disk: 1024 bytes/);
  assert.match(text, /Largest file: 1024 bytes/);
});

// Every published part of the program has a packed copy that unpacks to it,
// and nothing else has one. Returns how large the copies are together.
function checkPressed(play) {
  const names = readdirSync(play);
  const packed = names.filter(file => file.endsWith(".br"));
  assert.deepEqual(packed.sort(), names.filter(file => file.endsWith(".wasm")).map(file => `${file}.br`).sort());
  return packed.reduce((sum, file) => {
    const bytes = readFileSync(join(play, file));
    assert.ok(brotliDecompressSync(bytes).equals(readFileSync(join(play, file.slice(0, -3)))), file);
    return sum + bytes.length;
  }, 0);
}

test("every part of the program is packed as well", async t => {
  const { root } = fixture(t, 2 * MiB + 5);
  const result = packageWasm(root, 1);
  result.sent = await pressWasm(root);
  assert.equal(result.count, 3);
  assert.equal(result.sent, checkPressed(join(root, "play")));
  assert.match(formatReport(root, result), new RegExp(`Sent to a browser as: ${result.sent} bytes`));
});

test("a browser gets the packed copy if it can unpack it, and the plain file whenever that fails", async t => {
  // Node knows nothing of `encodeBody`, without which Cloudflare would pack
  // it a second time.
  const made = [];
  const Plain = Response;
  globalThis.Response = class extends Plain {
    constructor(body, init) {
      super(body, init);
      made.push(init);
    }
  };
  t.after(() => { globalThis.Response = Plain; });
  const plain = new Plain("plain");
  const ask = async (accepts, answer, seenByCloudflare) => {
    const asked = [];
    const response = await onRequestGet({
      request: {
        url: "https://example.com/play/client-1.part0-2.wasm?again",
        headers: new Headers({ "Accept-Encoding": seenByCloudflare ? "br, gzip" : accepts }),
        cf: seenByCloudflare && { clientAcceptEncoding: accepts },
      },
      env: { ASSETS: { fetch: async url => { asked.push(String(url)); return answer(); } } },
      next: async () => plain,
    });
    return { response, asked };
  };
  const packed = () => new Plain("packed", { headers: { ETag: '"1"', "X-Frame-Options": "DENY" } });

  for (const seenByCloudflare of [false, true]) {
    for (const accepts of ["gzip, deflate, br, zstd", "br", "gzip,br"]) {
      const { response, asked } = await ask(accepts, packed, seenByCloudflare);
      assert.deepEqual(asked, ["https://example.com/play/client-1.part0-2.wasm.br"]);
      assert.equal(await response.text(), "packed", accepts);
      assert.equal(made.pop().encodeBody, "manual");
      assert.deepEqual(Object.fromEntries(response.headers), {
        "cache-control": "public, max-age=31536000, immutable",
        "content-encoding": "br",
        "content-type": "application/wasm",
        etag: '"1"',
        vary: "Accept-Encoding",
        "x-frame-options": "DENY",
      });
    }
    for (const accepts of ["gzip", "", "br;q=0, gzip", "zebra"]) {
      const { response, asked } = await ask(accepts, packed, seenByCloudflare);
      assert.equal(response, plain, accepts);
      assert.deepEqual(asked, []);
    }
  }
  // It isn't there, Pages answers with its own page, or nothing answers.
  for (const answer of [
    () => new Plain("", { status: 404 }),
    () => new Plain("<html>", { headers: { "Content-Type": "text/html; charset=utf-8" } }),
    () => { throw new Error("no answer"); },
  ]) {
    assert.equal((await ask("br", answer)).response, plain);
  }
  assert.deepEqual(made, []);
});

test("only the program goes through the function", () => {
  const routes = JSON.parse(readFileSync(new URL("../site/_routes.json", import.meta.url), "utf8"));
  assert.deepEqual(routes, { version: 1, include: ["/play/*.wasm"], exclude: [] });
});

// Pages answers a file it doesn't have with the nearest 404.html above it,
// or else with the landing page, as if that were the file. site/_headers
// would have the browser keep that for a year.
test("a file of the game that is gone is not found, rather than the landing page", () => {
  const page = readFileSync(new URL("../site/play/404.html", import.meta.url), "utf8");
  assert.match(page, /href="\/play\/"/);
  assert.doesNotMatch(page, /<script/);
  if (process.env.TEST_SITE) {
    assert.equal(readFileSync(join(process.env.TEST_SITE, "play/404.html"), "utf8"), page);
  }
});

// Two parts of an empty module, and a `fetch` that answers from `answers`:
// for each part a list with one answer per time it is asked for (the last
// one again after that). An answer is bytes, a status or a function.
const pieces = [Buffer.from("0061736d", "hex"), Buffer.from("01000000", "hex")];
const parts = pieces.map((bytes, i) => ({ url: `part${i}`, size: bytes.length, integrity: integrityOf(bytes) }));
const quick = { pause: 1, patience: 40 };

function serve(t, answers) {
  const asked = parts.map(() => []);
  const errors = [];
  globalThis.dispatchEvent = event => {
    errors.push(event.detail);
    return true;
  };
  t.mock.method(globalThis, "fetch", async (url, options) => {
    const i = parts.findIndex(part => part.url === url);
    const answer = answers[i][Math.min(asked[i].length, answers[i].length - 1)];
    asked[i].push(options);
    if (typeof answer === "function") return answer(options);
    if (typeof answer === "number") return new Response("", { status: answer });
    return new Response(answer);
  });
  return { asked, errors };
}

// A connection that brings `bytes` and then nothing, until it is given up.
const stalls = bytes => ({ signal }) => new Response(new ReadableStream({
  start(controller) {
    if (bytes) controller.enqueue(bytes);
    signal.addEventListener("abort", () => controller.error(signal.reason));
  },
}));
const drops = bytes => () => new Response(new ReadableStream({
  pull(controller) {
    if (!bytes) return controller.error(new TypeError("network error"));
    controller.enqueue(bytes);
    bytes = undefined;
  },
}));

test("asks for every part at once, counts them and compiles them in order", async t => {
  let letFirstGo;
  const first = new Promise(done => { letFirstGo = done; });
  const { asked, errors } = serve(t, [[async () => { await first; return new Response(pieces[0]); }], [pieces[1]]]);
  const game = downloadGame(parts, quick);
  assert.equal(globalThis.gameDownload, game);
  assert.deepEqual(asked.map(times => times.length), [1, 1]);
  assert.equal(game.total, 8);
  while (game.received < 4) await new Promise(setImmediate);
  letFirstGo();
  await WebAssembly.instantiateStreaming(game.response);
  assert.equal(game.received, 8);
  assert.equal(game.verified, true);
  assert.deepEqual(errors, []);
});

test("nothing is asked for while the page has a question", async t => {
  const { asked } = serve(t, [[pieces[0]], [pieces[1]]]);
  let answer;
  globalThis.gameMayLoad = new Promise(done => { answer = done; });
  t.after(() => delete globalThis.gameMayLoad);
  const game = downloadGame(parts, quick);
  await new Promise(done => setTimeout(done, 2 * quick.patience));
  assert.deepEqual(asked.map(times => times.length), [0, 0]);
  answer();
  await WebAssembly.instantiateStreaming(game.response);
  assert.deepEqual(asked.map(times => times.length), [1, 1]);
});

test("a part that drops, stalls or meets a busy server is asked for again", async t => {
  const half = pieces[0].subarray(0, 2);
  const { asked, errors } = serve(t, [[drops(half), stalls(half), 503, pieces[0]], [stalls(), pieces[1]]]);
  const game = downloadGame(parts, quick);
  const seen = [];
  const watch = setInterval(() => seen.push(game.received), 1);
  await WebAssembly.instantiateStreaming(game.response);
  clearInterval(watch);
  assert.deepEqual(asked.map(times => times.length), [4, 2]);
  assert.deepEqual(seen, [...seen].sort((a, b) => a - b), "the bar never goes back");
  assert.equal(game.received, 8);
  assert.deepEqual(errors, []);
});

test("a slow part is not given up while another still comes", async t => {
  const drip = bytes => () => new Response(new ReadableStream({
    async pull(controller) {
      await new Promise(done => setTimeout(done, 25));
      controller.enqueue(bytes.subarray(0, 1));
      bytes = bytes.subarray(1);
      if (!bytes.length) controller.close();
    },
  }));
  const late = () => new Promise(done => setTimeout(() => done(new Response(pieces[1])), 90));
  const { asked } = serve(t, [[drip(pieces[0])], [late]]);
  await WebAssembly.instantiateStreaming(downloadGame(parts, quick).response);
  assert.deepEqual(asked.map(times => times.length), [1, 1]);
});

test("a damaged copy is fetched once more past the cache", async t => {
  let duringRetry;
  const retry = () => {
    duringRetry = { received: game.received, verified: game.verified };
    return new Response(pieces[0]);
  };
  const { asked, errors } = serve(t, [[Buffer.from("ffffffff", "hex"), retry], [pieces[1]]]);
  const game = downloadGame(parts, quick);
  await WebAssembly.instantiateStreaming(game.response);
  assert.deepEqual(duringRetry, { received: game.total, verified: false });
  assert.equal(game.verified, true);
  assert.deepEqual(asked[0].map(options => options.cache), ["default", "reload"]);
  assert.deepEqual(errors, []);
});

test("time offline doesn't count as a try", async t => {
  const { asked } = serve(t, [[drops()], [pieces[1]]]);
  const own = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  const navigator = { get onLine() { return asked[0].length >= 20; } };
  Object.defineProperty(globalThis, "navigator", { configurable: true, value: navigator });
  t.after(() => own ? Object.defineProperty(globalThis, "navigator", own) : delete globalThis.navigator);
  await assert.rejects(downloadGame(parts, { ...quick, tries: 3 }).response.arrayBuffer(), /part 1\/2.*network error/);
  assert.ok(asked[0].length >= 20, `${asked[0].length} tries`);
});

test("a part that can't be had is reported once, and the rest is called off", async t => {
  const cases = [
    { answers: [404], tries: 1, says: /HTTP 404/ },
    { answers: [500], tries: 6, says: /HTTP 500/ },
    { answers: [Buffer.from("x")], tries: 2, says: /wrong length/ },
    { answers: [Buffer.from("too long")], tries: 2, says: /wrong length/ },
    { answers: [Buffer.from("ffffffff", "hex")], tries: 2, says: /integrity mismatch/ },
  ];
  for (const { answers, tries, says } of cases) {
    const { asked, errors } = serve(t, [[stalls()], answers]);
    const game = downloadGame(parts, { ...quick, patience: 10000 });
    await assert.rejects(game.response.arrayBuffer(), /part 1\/2|part 2\/2/);
    assert.deepEqual(asked.map(times => times.length), [1, tries], String(says));
    assert.equal(errors.length, 1);
    assert.match(errors[0], /part 2\/2.*Please reload/);
    assert.equal(game.error, errors[0]);
    fetch.mock.restore();
  }
});

if (process.env.TEST_SITE) {
  test("actual Trunk output: verify shipped site and exercise splitting even below cap", t => {
    const site = process.env.TEST_SITE;
    checkSite(site);
    const play = join(site, "play");
    const html = readFileSync(join(play, "index.html"), "utf8");
    assert.match(html, /game-download-error/);
    assert.match(html, /<html data-game-version="\d+\.\d+\.\d+"/);
    checkScripts(site, html);
    const sent = checkPressed(play);
    const files = readdirSync(play).filter(f => f.endsWith(".wasm"));
    let bytes;
    if (files.length === 1) {
      bytes = readFileSync(join(play, files[0]));
      const digest = createHash("sha384").update(bytes).digest("base64");
      assert.ok(html.includes(`integrity="sha384-${digest}"`), "preload integrity must match the single wasm file");
      const { root } = fixture(t, 8, html);
      rmSync(join(root, "play", name));
      writeFileSync(join(root, "play", files[0]), bytes);
      packageWasm(root, 1);
      assert.ok(reassemble(root).equals(bytes));
    } else {
      bytes = reassemble(site);
      assert.ok(!files.some(file => /_bg\.wasm$/.test(file)), "the unsplit module must be removed");
    }
    assert.ok(bytes.length > 1000000 && WebAssembly.validate(bytes));
    // Check both Trunk's published files and the versioned asset paths
    // compiled into the shipped module, even when it's split into parts.
    const menu = join(play, "assets/menu");
    const scenes = ["express", "harbor", "lantern", "rome", "terrace", "thebes"];
    const files1080 = scenes.map(scene => `${scene}-1080.webp`);
    const expected = [...files1080, "wordmark.png", "pause.png", "settings.webp"];
    assert.deepEqual(readdirSync(menu).sort(), expected.sort());
    for (const name of expected) {
      assert.ok(readFileSync(join(menu, name)).length > 0, name);
      assert.ok(bytes.includes(`menu/${name}`), name);
    }
    for (const scene of scenes) {
      for (const height of [1440, 2160]) {
        const path = `menu/${scene}-${height}.webp`;
        assert.equal(bytes.includes(path), false, path);
      }
    }
    console.log(`Validated wasm ${bytes.length} bytes (${(bytes.length / MiB).toFixed(2)} MiB) from ${files.length} shipped file(s) in ${site}, sent as ${sent} bytes`);
  });
}
