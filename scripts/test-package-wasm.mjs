import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { checkSite, formatReport, packageWasm, wasmResponse } from "./package-wasm.mjs";

const MiB = 1024 * 1024;
const name = "client-123abc_bg.wasm";
const page = `<link rel="modulepreload" href="/play/client-123abc.js">
<link rel="preload" href="/play/${name}" integrity="sha384-old">
<script type="module">const wasm = await init({module_or_path:'/play/${name}'});
dispatchEvent(new CustomEvent("TrunkApplicationStarted",{detail:{wasm}}));</script>`;

// Trunk 0.22.2 injects this shape (spaces, crossorigin, as=fetch, and the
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
  const matched = html.match(/wasmResponse\(parts\)[\s\S]*?\}\)\((\[.*?\])\)/);
  assert.ok(matched, "split page must inline wasmResponse(parts)");
  const parts = JSON.parse(matched[1]);
  assert.equal(readdirSync(join(root, "play")).filter(f => f.endsWith(".wasm")).length, parts.length);
  assert.ok(html.includes("TrunkApplicationStarted"));
  assert.match(html, /game-download-error/);
  return Buffer.concat(parts.map(({ url, integrity, size }) => {
    assert.ok(html.includes(`href="${url}"`));
    const bytes = readFileSync(join(root, url));
    assert.equal(size, bytes.length);
    const digest = createHash("sha256").update(bytes).digest();
    assert.equal(integrity, `sha256-${digest.toString("base64")}`);
    assert.ok(url.includes(digest.toString("hex").slice(0, 16)), url);
    return bytes;
  }));
}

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

test("browser stream preserves order and reports a missing, short, or corrupt piece", async t => {
  const first = Buffer.from("0061736d", "hex");
  const last = Buffer.from("01000000", "hex");
  const parts = [
    { url: "first", size: first.length, integrity: integrityOf(first) },
    { url: "last", size: last.length, integrity: integrityOf(last) },
  ];
  let lastBody = last;
  let lastStatus = 200;
  const seen = [];
  globalThis.dispatchEvent = event => {
    seen.push(event.detail);
    return true;
  };
  t.mock.method(globalThis, "fetch", async url => {
    if (url === "first") return new Response(first);
    return new Response(lastBody, { status: lastStatus });
  });
  await WebAssembly.instantiateStreaming(wasmResponse(parts));
  assert.equal(seen.length, 0);

  lastStatus = 404;
  lastBody = Buffer.alloc(0);
  await assert.rejects(wasmResponse(parts).arrayBuffer(), /part 2\/2.*HTTP 404/);

  lastStatus = 200;
  lastBody = Buffer.from("x");
  await assert.rejects(wasmResponse(parts).arrayBuffer(), /part 2\/2.*wrong length/);

  lastBody = Buffer.from("ffffffff", "hex");
  await assert.rejects(wasmResponse(parts).arrayBuffer(), /part 2\/2.*integrity mismatch/);
  assert.equal(seen.length, 3);
  for (const detail of seen) {
    assert.match(detail, /part 2\/2/);
    assert.match(detail, /Please reload/);
  }
});

if (process.env.TEST_SITE) {
  test("actual Trunk output: verify shipped site and exercise splitting even below cap", t => {
    const site = process.env.TEST_SITE;
    checkSite(site);
    const play = join(site, "play");
    const html = readFileSync(join(play, "index.html"), "utf8");
    assert.match(html, /game-download-error/);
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
    console.log(`Validated wasm ${bytes.length} bytes (${(bytes.length / MiB).toFixed(2)} MiB) from ${files.length} shipped file(s) in ${site}`);
  });
}
