// Exercise the shipped links and script against local GitHub API responses.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

const root = process.env.TEST_SITE || "site";
const html = readFileSync(root + "/index.html", "utf8");
const script = readFileSync(root + "/downloads.js", "utf8");
const releases = "https://github.com/Nikolay-Pomytkin/rise-of-empires/releases/";
const name = suffix => "RiseOfEmpires-" + suffix;
const packages = ["windows-x64.zip", "macos-universal.zip", "linux-x64.tar.gz", "linux-arm64.tar.gz"];
const images = ["linux-x64.AppImage", "linux-arm64.AppImage"];
const asset = suffix => ({
  name: name(suffix),
  browser_download_url: releases + "download/v1.0.0/" + name(suffix),
  size: 3 * 1024 * 1024,
  state: "uploaded",
});

async function open({ assets, status = 200, platform = "Linux x86_64", architecture } = {}) {
  // Only the elements downloads.js uses. Start each with the static HTML's
  // real href and visibility so offline fallback is tested too.
  const nodes = new Map();
  for (const [tag, kind, key] of html.matchAll(/<[^>]*?\s(id|data-download|data-platform|data-meta|data-archive)="([^"]+)"[^>]*>/g)) {
    nodes.set(kind + ":" + key, {
      href: tag.match(/href="([^"]+)"/)?.[1],
      hidden: /\shidden\b/.test(tag),
      textContent: "",
      classList: { add() {} },
      setAttribute(key, value) { this[key] = value; },
      removeAttribute(key) { delete this[key]; },
    });
  }
  const get = (kind, key) => nodes.get(kind + ":" + key);
  const document = {
    getElementById: key => get("id", key),
    querySelector(selector) {
      const [, kind, key] = selector.match(/\[([\w-]+)="([^"]+)"\]/);
      return get(kind, key);
    },
  };
  const navigator = { platform };
  if (architecture) navigator.userAgentData = { getHighEntropyValues: async () => ({ architecture }) };
  const fetch = async () => {
    if (!status) throw new Error("offline");
    return { status, ok: status === 200, json: async () => ({ tag_name: "v1.0.0", assets }) };
  };
  runInNewContext(script, { document, navigator, fetch });
  await new Promise(setImmediate);
  return {
    link: key => get("data-download", key),
    meta: key => get("data-meta", key).textContent,
    archive: key => get("data-archive", key),
    id: document.getElementById,
  };
}

test("offline and rate-limited visitors keep the four stable download links", async () => {
  assert.doesNotMatch(html, /href="[^"]+\.AppImage"/);
  for (const status of [0, 403, 429]) {
    const page = await open({ status });
    for (const [i, key] of ["windows", "macos", "linux", "linux-arm64"].entries()) {
      assert.equal(page.link(key).href, releases + "latest/download/" + name(packages[i]));
    }
    assert.ok(page.id("linux-manual").hidden && page.id("linux-install").hidden);
  }
});

test("a pre-updater release still offers the two Linux tarballs", async () => {
  const page = await open({ assets: packages.map(asset), platform: "Linux aarch64" });
  assert.equal(page.link("linux").href, asset(packages[3]).browser_download_url);
  assert.equal(page.link("linux-arm64").href, asset(packages[2]).browser_download_url);
  assert.ok(page.id("linux-manual").hidden && page.id("linux-install").hidden);
  assert.match(page.meta("linux"), /\.tar\.gz$/);
});

test("AppImages follow the detected architecture and leave both manual downloads available", async () => {
  for (const architecture of ["x86", "arm"]) {
    const page = await open({ assets: [...packages, ...images].map(asset), architecture });
    const first = architecture === "arm" ? 1 : 0;
    assert.equal(page.link("linux").href, asset(images[first]).browser_download_url);
    assert.equal(page.link("linux-arm64").href, asset(images[1 - first]).browser_download_url);
    assert.equal(page.meta("linux"), "v1.0.0 · 3 MB · .AppImage");
    assert.ok(!page.id("linux-manual").hidden && !page.id("linux-install").hidden);
    for (const arch of ["x64", "arm64"]) {
      assert.equal(page.archive(arch).href, asset("linux-" + arch + ".tar.gz").browser_download_url);
      assert.ok(!page.archive(arch).hidden);
    }
    assert.equal(page.link("windows").href, asset(packages[0]).browser_download_url);
    assert.equal(page.link("macos").href, asset(packages[1]).browser_download_url);
  }
});

test("each architecture requires a completed upload and no missing archive is linked", async () => {
  for (const partial of [{ state: "starter" }, { size: 0 }, { browser_download_url: "" }]) {
    const page = await open({ assets: [asset(images[0]), asset(packages[3]), { ...asset(images[1]), ...partial }] });
    assert.equal(page.link("linux").href, asset(images[0]).browser_download_url);
    assert.equal(page.link("linux-arm64").href, asset(packages[3]).browser_download_url);
    assert.ok(page.id("linux-manual").hidden);
    assert.equal(page.link("macos").href, undefined);
  }
  const empty = await open({ status: 404 });
  for (const key of ["windows", "macos", "linux", "linux-arm64"]) assert.equal(empty.link(key).href, undefined);
});
