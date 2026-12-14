// Post-process a finished Trunk site, not `trunk serve`. The pieces are
// byte ranges of ONE linked module, not independently executable programs.
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, statSync, unlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const MiB = 1024 * 1024;
const pagesLimit = 25 * MiB;

// Inlined into Trunk's module script only when splitting. Preload links
// start downloads in parallel; drain them in order. SRI and a SHA-256 check
// each run before the bytes reach the compiler, including a 200 HTML
// fallback for a 404. Length is checked as well.
export function wasmResponse(parts) {
  let index = 0;
  async function sha256Base64(buffer) {
    const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", buffer));
    let binary = "";
    for (const byte of digest) binary += String.fromCharCode(byte);
    return btoa(binary);
  }
  return new Response(new ReadableStream({
    async pull(controller) {
      const { url, integrity, size } = parts[index++];
      try {
        const response = await fetch(url, { integrity });
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        const bytes = await response.arrayBuffer();
        if (bytes.byteLength !== size) throw new Error("wrong length");
        const expected = typeof integrity === "string" && integrity.startsWith("sha256-")
          ? integrity.slice("sha256-".length)
          : "";
        if (!expected || await sha256Base64(bytes) !== expected) throw new Error("integrity mismatch");
        controller.enqueue(new Uint8Array(bytes));
        if (index === parts.length) controller.close();
      } catch (error) {
        // instantiateStreaming can replace a stream error with a generic
        // TypeError. Let the loading screen keep the useful message.
        const message = `Could not load game part ${index}/${parts.length}. Please reload to try again.`;
        globalThis.dispatchEvent?.(new CustomEvent("game-download-error", { detail: message }));
        throw new Error(`${message} ${error.message}`);
      }
    },
  }), { headers: { "Content-Type": "application/wasm" } });
}

function chunkedHtml(html, filename, parts) {
  // Only substitute the URL, leaving Trunk's JS import, bindings and
  // TrunkApplicationStarted event in place. Fail closed on template changes.
  const url = `/play/${filename}`;
  const preload = parts.map(({ url, integrity }) =>
    `<link rel="preload" href="${url}" as="fetch" type="application/wasm" crossorigin integrity="${integrity}">`
  ).join("\n");
  const expression = `(${wasmResponse.toString()})(${JSON.stringify(parts)})`;
  let links = 0;
  let calls = 0;
  html = html.replace(/<link\b[^>]*>/gi, tag => {
    if (!tag.includes(url) || !tag.includes("preload")) return tag;
    links++;
    return preload;
  }).replace(/(module_or_path\s*:\s*|\binit\(\s*)(['"])([^'"]+)\2/g, (match, prefix, _, path) => {
    if (path !== url) return match;
    calls++;
    return prefix + expression;
  });
  if (links !== 1 || calls !== 1 || html.includes(url)) {
    throw new Error(`Unexpected Trunk WASM preload or initializer for ${url}`);
  }
  return html;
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

export function formatReport(site, { wasm, size, count }) {
  const assets = directoryUsage(join(site, "play", "assets"));
  const whole = directoryUsage(site);
  return [
    `Bevy wasm artifact: ${wasm} (${size} bytes, ${mebibytes(size)} MiB) in ${count} file(s)`,
    `Play assets on disk: ${assets.bytes} bytes (${mebibytes(assets.bytes)} MiB) across ${assets.files} files. A match fetches the files it needs.`,
    `Whole site on disk: ${whole.bytes} bytes (${mebibytes(whole.bytes)} MiB) across ${whole.files} files, including the landing page and wiki.`,
    `Largest file: ${whole.largest} bytes (${mebibytes(whole.largest)} MiB) ${whole.largestPath}. Each file must stay within 25 MiB.`,
    "Web budget: 400 MB for the compressed bundle and all assets downloaded from a cold start through a full match. See docs/packaging.md.",
  ].join("\n");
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
  // No loader changes below the cap unless explicitly testing smaller parts.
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
  checkSite(site);
  return { wasm, size: bytes.length, count: Math.ceil(bytes.length / step) };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const site = process.argv[2];
  if (!site) {
    console.error("usage: node scripts/package-wasm.mjs <site-dir>");
    process.exit(1);
  }
  console.log(formatReport(site, packageWasm(site, process.env.WASM_PART_MIB)));
}
