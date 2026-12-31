// Post-process a finished Trunk site, not `trunk serve`. The pieces are
// byte ranges of ONE linked module, not independently executable programs.
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, statSync, unlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { promisify } from "node:util";
import { brotliCompress, brotliDecompressSync, constants } from "node:zlib";

const MiB = 1024 * 1024;
const pagesLimit = 25 * MiB;

// Inlined into the page's head, only when splitting. It asks for every part
// at once, counts in `gameDownload` what has arrived, for the loading screen
// (client/index.html), and hands the parts in order to the compiler, each
// only after its length and its SHA-256 are right: a 404 can come as 200
// with a page of HTML.
//
// Players have slow and unsteady connections, so nothing here is late as
// long as something still comes. A part whose connection drops, or that gets
// nothing for `patience` ms while no other part does either, is asked for
// again, `tries` times in all, waiting twice as long each time. Time spent
// offline doesn't count. A damaged part is fetched once more past the
// browser's cache, and one the server says it doesn't have is not asked for
// again.
//
// Where the page has a question first (`gameMayLoad`, in client/index.html),
// nothing is asked for until it is answered.
export function downloadGame(parts, { tries = 6, pause = 1000, patience = 20000 } = {}) {
  const game = { received: 0, total: 0, verified: false, error: null, response: null };
  for (const { size } of parts) game.total += size;
  const arrived = parts.map(() => 0);
  const asking = new Set();
  let heard = Date.now();
  let left = parts.length;
  const problem = (message, more) => Object.assign(new Error(message), more);
  const wait = ms => new Promise(done => setTimeout(done, ms));

  async function sha256Base64(bytes) {
    const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
    let binary = "";
    for (const byte of digest) binary += String.fromCharCode(byte);
    return btoa(binary);
  }

  async function ask(i, signal, cache) {
    const { url, integrity, size } = parts[i];
    const response = await fetch(url, { signal, cache });
    if (!response.ok) {
      const gone = response.status >= 400 && response.status < 500 && ![408, 425, 429].includes(response.status);
      throw problem(`HTTP ${response.status}`, { gone });
    }
    const bytes = new Uint8Array(size);
    let at = 0;
    const reader = response.body.getReader();
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      if (at + value.length > size) throw problem("wrong length", { damaged: true });
      bytes.set(value, at);
      at += value.length;
      heard = Date.now();
      // A part that starts over never takes the bar back.
      if (at > arrived[i]) {
        game.received += at - arrived[i];
        arrived[i] = at;
      }
    }
    if (at !== size) throw problem("wrong length", { damaged: true });
    if (`sha256-${await sha256Base64(bytes)}` !== integrity) throw problem("integrity mismatch", { damaged: true });
    return bytes;
  }

  async function part(i) {
    let cache = "default";
    for (let tried = 1; ; tried++) {
      const stop = new AbortController();
      asking.add(stop);
      try {
        return await ask(i, stop.signal, cache);
      } catch (error) {
        if (game.error || error.gone || tried >= (error.damaged ? 2 : tries)) throw error;
        if (error.damaged) cache = "reload";
        if (globalThis.navigator?.onLine === false) tried--;
      } finally {
        asking.delete(stop);
      }
      await wait(Math.min(pause * 2 ** Math.max(tried - 1, 0), 10 * pause));
    }
  }

  const stopAll = () => { for (const stop of asking) stop.abort(); };
  const watch = setInterval(() => {
    if (Date.now() - heard < patience) return;
    heard = Date.now();
    stopAll();
  }, Math.min(patience, 1000));
  const begin = i => globalThis.gameMayLoad?.then(() => {
    heard = Date.now();
    return part(i);
  }) ?? part(i);
  const loads = parts.map((_, i) => begin(i).catch(error => {
    // instantiateStreaming can replace a stream error with a generic
    // TypeError. Let the loading screen keep the useful message.
    const message = `Could not load game part ${i + 1}/${parts.length}. Please reload to try again.`;
    if (!game.error) {
      game.error = message;
      globalThis.dispatchEvent?.(new CustomEvent("game-download-error", { detail: message }));
      stopAll();
    }
    throw new Error(`${message} ${error.message}`);
  }).finally(() => {
    if (--left === 0) {
      clearInterval(watch);
      // received is a high-water mark and can include a damaged copy.
      game.verified = !game.error;
    }
  }));
  // Each is waited for in its turn below.
  for (const load of loads) load.catch(() => {});

  let next = 0;
  game.response = new Response(new ReadableStream({
    async pull(controller) {
      controller.enqueue(await loads[next]);
      loads[next++] = null;
      if (next === parts.length) controller.close();
    },
  }), { headers: { "Content-Type": "application/wasm" } });
  globalThis.gameDownload = game;
  return game;
}

function chunkedHtml(html, filename, parts) {
  // Only substitute the URL, leaving Trunk's JS import, bindings and
  // TrunkApplicationStarted event in place. Fail closed on template changes.
  const url = `/play/${filename}`;
  const download = `<script>(${downloadGame.toString()})(${JSON.stringify(parts)});</script>`;
  let links = 0;
  let calls = 0;
  html = html.replace(/<link\b[^>]*>/gi, tag => {
    if (!tag.includes(url) || !tag.includes("preload")) return tag;
    links++;
    return download;
  }).replace(/(module_or_path\s*:\s*|\binit\(\s*)(['"])([^'"]+)\2/g, (match, prefix, _, path) => {
    if (path !== url) return match;
    calls++;
    return `${prefix}gameDownload.response`;
  });
  if (links !== 1 || calls !== 1 || html.includes(url)) {
    throw new Error(`Unexpected Trunk WASM preload or initializer for ${url}`);
  }
  return html;
}

// wasm-bindgen reuses snippet paths even when the JS changes. A browser
// with an older copy then rejects the new page's integrity check. Move the
// entry module and its relative imports together, preserving the bytes Trunk
// signed and the URLs that picture workers derive from import.meta.url.
function versionScripts(dir) {
  if (!existsSync(join(dir, "snippets"))) return;
  const entries = readdirSync(dir).filter(name => /^client-[\da-f]+\.js$/.test(name));
  if (entries.length !== 1) throw new Error("Expected one Trunk entry script in play/");
  const [entry] = entries;
  const index = join(dir, "index.html");
  const html = readFileSync(index, "utf8");
  if (!html.includes(`/play/${entry}`) || !html.includes("/play/snippets/")) {
    throw new Error("Unexpected Trunk script paths in play/index.html");
  }

  const hash = createHash("sha256");
  function add(path) {
    const file = join(dir, path);
    if (statSync(file).isDirectory()) {
      for (const name of readdirSync(file).sort()) add(`${path}/${name}`);
    } else {
      hash.update(path).update("\0").update(createHash("sha256").update(readFileSync(file)).digest());
    }
  }
  add(entry);
  add("snippets");
  const version = `client-${hash.digest("hex").slice(0, 16)}`;
  mkdirSync(join(dir, version));
  for (const name of [entry, "snippets"]) renameSync(join(dir, name), join(dir, version, name));
  writeFileSync(index, html
    .replaceAll(`/play/${entry}`, `/play/${version}/${entry}`)
    .replaceAll("/play/snippets/", `/play/${version}/snippets/`));
}

export function checkSite(directory) {
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) checkSite(path);
    else if (statSync(path).size > pagesLimit) throw new Error(`Over 25 MiB: ${path}`);
  }
}

function directoryUsage(directory, usage = { files: 0, bytes: 0, largest: 0, largestPath: "" }) {
  if (!existsSync(directory)) return usage;
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) directoryUsage(path, usage);
    else if (entry.isFile()) {
      const size = statSync(path).size;
      usage.files += 1;
      usage.bytes += size;
      if (size > usage.largest) {
        usage.largest = size;
        usage.largestPath = path;
      }
    }
  }
  return usage;
}

function mebibytes(bytes) {
  return (bytes / MiB).toFixed(2);
}

export function formatReport(site, { wasm, size, count, sent }) {
  const assets = directoryUsage(join(site, "play", "assets"));
  const whole = directoryUsage(site);
  return [
    `Bevy wasm artifact: ${wasm} (${size} bytes, ${mebibytes(size)} MiB) in ${count} file(s)`,
    ...(sent ? [`Sent to a browser as: ${sent} bytes (${mebibytes(sent)} MiB), packed with brotli.`] : []),
    `Play assets on disk: ${assets.bytes} bytes (${mebibytes(assets.bytes)} MiB) across ${assets.files} files. A match fetches the files it needs.`,
    `Whole site on disk: ${whole.bytes} bytes (${mebibytes(whole.bytes)} MiB) across ${whole.files} files, including the landing page and wiki.`,
    `Largest file: ${whole.largest} bytes (${mebibytes(whole.largest)} MiB) ${whole.largestPath}. Each file must stay within 25 MiB.`,
    "Web budget: 400 MB for the compressed bundle and all assets downloaded from a cold start through a full match. See docs/packaging.md.",
  ].join("\n");
}

// Startup failures can happen before Rust publishes any telemetry context.
// Use the same workspace version as CARGO_PKG_VERSION, even with unsplit WASM.
export function stampGameVersion(site) {
  const manifest = readFileSync(new URL("../Cargo.toml", import.meta.url), "utf8");
  const version = manifest.match(/^version = "([\w.+-]+)"/m)?.[1];
  const index = join(site, "play", "index.html");
  const html = readFileSync(index, "utf8");
  if (!version || !/<html\b/.test(html)) throw new Error("Could not stamp the game version in play/index.html");
  writeFileSync(index, html.replace(/<html\b/, `<html data-game-version="${version}"`));
}

export function packageWasm(site, partMiB) {
  const dir = join(site, "play");
  const modules = readdirSync(dir).filter(name => name.endsWith(".wasm"));
  if (modules.length !== 1 || !/^client-[\da-f]+_bg\.wasm$/.test(modules[0])) {
    throw new Error("Expected one hashed Trunk client WASM in play/");
  }
  const [filename] = modules;
  const wasm = join(dir, filename);
  const bytes = readFileSync(wasm);
  if (!bytes.subarray(0, 8).equals(Buffer.from("0061736d01000000", "hex"))) {
    throw new Error(`Invalid WASM header: ${filename}`);
  }
  // Only split the Wasm above the cap unless testing smaller parts.
  const limit = Number(partMiB ?? (bytes.length > pagesLimit ? 12 : 25));
  if (!Number.isInteger(limit) || limit < 1 || limit > 25) {
    throw new Error("WASM_PART_MIB must be an integer from 1 to 25");
  }
  const step = limit * MiB;
  if (bytes.length > step) {
    const parts = [];
    for (let offset = 0; offset < bytes.length; offset += step) {
      const chunk = bytes.subarray(offset, offset + step);
      const digest = createHash("sha256").update(chunk).digest();
      const name = `${filename.slice(0, -5)}.part${parts.length}-${digest.toString("hex").slice(0, 16)}.wasm`;
      parts.push({ url: `/play/${name}`, integrity: `sha256-${digest.toString("base64")}`, size: chunk.length });
    }
    const index = join(dir, "index.html");
    const html = chunkedHtml(readFileSync(index, "utf8"), filename, parts);
    for (const [i, part] of parts.entries()) {
      const path = join(site, part.url);
      const data = bytes.subarray(i * step, (i + 1) * step);
      writeFileSync(path, data, { flag: "wx" });
      if (!readFileSync(path).equals(data)) throw new Error(`Part verification failed: ${path}`);
    }
    writeFileSync(index, html);
    unlinkSync(wasm);
  }
  versionScripts(dir);
  checkSite(site);
  return { wasm, size: bytes.length, count: Math.ceil(bytes.length / step) };
}

// Beside each file the program is published as, the same as small as brotli
// makes it, which takes too long to do for every visitor. Whoever can unpack
// it is sent this one instead (functions/play/[file].js).
export async function pressWasm(site) {
  const dir = join(site, "play");
  const press = promisify(brotliCompress);
  const names = readdirSync(dir).filter(name => name.endsWith(".wasm"));
  const sizes = await Promise.all(names.map(async name => {
    const bytes = readFileSync(join(dir, name));
    const pressed = await press(bytes, {
      params: {
        [constants.BROTLI_PARAM_QUALITY]: constants.BROTLI_MAX_QUALITY,
        [constants.BROTLI_PARAM_LGWIN]: constants.BROTLI_MAX_WINDOW_BITS,
        [constants.BROTLI_PARAM_SIZE_HINT]: bytes.length,
      },
    });
    if (!brotliDecompressSync(pressed).equals(bytes)) throw new Error(`Doesn't unpack to what it was: ${name}`);
    writeFileSync(join(dir, `${name}.br`), pressed);
    return pressed.length;
  }));
  return sizes.reduce((sum, size) => sum + size, 0);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const site = process.argv[2];
  if (!site) {
    console.error("usage: node scripts/package-wasm.mjs <site-dir>");
    process.exit(1);
  }
  stampGameVersion(site);
  const published = packageWasm(site, process.env.WASM_PART_MIB);
  published.sent = await pressWasm(site);
  checkSite(site);
  console.log(formatReport(site, published));
}
