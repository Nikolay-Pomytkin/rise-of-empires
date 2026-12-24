// The game's program as the build packed it (scripts/package-wasm.mjs), for
// every browser that unpacks brotli. Cloudflare packs files on their way out
// too, but in a hurry: the game came out half as large again.
//
// Only what site/_routes.json names comes through here. Whatever this can't
// answer goes out as if it weren't there, from the file of the same name.
export async function onRequestGet({ request, env, next }) {
  // By the time a function sees it, Cloudflare has rewritten the header.
  const accepted = request.cf?.clientAcceptEncoding ?? request.headers.get("Accept-Encoding") ?? "";
  if (!/(^|,)\s*br\s*(,|$)/i.test(accepted)) return next();
  let packed;
  try {
    const url = new URL(request.url);
    packed = await env.ASSETS.fetch(new URL(`${url.pathname}.br`, url));
  } catch {
    return next();
  }
  // Pages answers a file it doesn't have with a page.
  if (packed.status !== 200 || packed.headers.get("Content-Type")?.includes("html")) return next();
  const headers = new Headers(packed.headers);
  headers.set("Content-Type", "application/wasm");
  headers.set("Content-Encoding", "br");
  headers.set("Vary", "Accept-Encoding");
  // The name says what is in it.
  headers.set("Cache-Control", "public, max-age=31536000, immutable");
  // "manual": it is packed already, so pass it on as it is.
  return new Response(packed.body, { headers, encodeBody: "manual" });
}
