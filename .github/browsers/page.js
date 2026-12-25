// Runs in the game's page before anything else: keeps what the page says and hears, times frames, and asks the lab's server what to do next.
(() => {
  const lab = window.__lab = { logs: [], heard: [], frames: [], on: false, beacons: [], blocked: [], audio: [], starts: 0, at: {}, id: Math.random().toString(36).slice(2) };
  const realNow = performance.now.bind(performance), now = () => Math.round(realNow()), text = a => { try { return a instanceof Error ? `${a.name}: ${a.message}` : typeof a === 'object' ? JSON.stringify(a) : String(a); } catch { return String(a); } };
  for (const k of ['error', 'warn', 'info', 'log', 'debug']) { const f = console[k]; console[k] = function (...a) { if (lab.logs.length < 4000) lab.logs.push([now(), k, a.map(text).join(' ').replace(/%c|color:[^;]+;?|background:[^;]+;?/g, '').slice(0, 400)]); if (/Entering game/.test(a[0])) lab.entered(); return f.apply(this, a); }; }
  addEventListener('error', e => lab.logs.push([now(), 'EXCEPTION', `${e.message} ${e.filename}:${e.lineno} ${e.error?.stack ?? ''}`.slice(0, 600)]), true);
  addEventListener('unhandledrejection', e => lab.logs.push([now(), 'REJECTED', text(e.reason).slice(0, 600)]));
  // Nothing leaves this machine. The server's policy (connect-src 'self') stops it too.
  const real = window.fetch.bind(window), here = u => { try { return new URL(u, location.href).origin === location.origin || /^(data|blob):/.test(String(u)); } catch { return false; } };
  window.fetch = (u, o) => { const to = u instanceof Request ? u.url : String(u); if (here(to)) return real(u, o); lab.blocked.push('fetch ' + to.slice(0, 120)); return Promise.reject(new TypeError('blocked by the lab')); };
  navigator.sendBeacon = (u, b) => { lab.beacons.push([String(u), String(b).slice(0, 300)]); return true; };
  const open = XMLHttpRequest.prototype.open; XMLHttpRequest.prototype.open = function (m, u, ...r) { if (!here(u)) { lab.blocked.push('xhr ' + u); throw new Error('blocked by the lab'); } return open.call(this, m, u, ...r); };
  const WS = window.WebSocket; window.WebSocket = function (u, ...r) { lab.blocked.push('ws ' + u); throw new Error('blocked by the lab'); }; window.WebSocket.prototype = WS.prototype;
  window.open = u => { lab.blocked.push('open ' + u); return null; };
  const q = new URLSearchParams(location.search), seed = +(q.get('seed') ?? 7);
  if (location.pathname.startsWith('/play')) {
    { let s = seed; Math.random = () => (s = s * 16807 % 2147483647) / 2147483647; }
    try { if (!localStorage.getItem('rise-rts.settings')) localStorage.setItem('rise-rts.settings', window.__labSettings); } catch (e) { lab.logs.push([now(), 'STORAGE', String(e)]); }
  }
  try { if (localStorage.getItem('lab.nofull')) Object.defineProperty(Document.prototype, 'fullscreenEnabled', { get: () => false }); } catch {}
  const raf = window.requestAnimationFrame.bind(window);
  // With `lab.still = n` a match goes by a clock of its own from its first frame on, a thirtieth of a second a frame, and stands still after n frames: the same moment in every build.
  let at = null; performance.now = () => at ?? lab.virtual ?? (lab.freed ? lab.freed.from + realNow() - lab.freed.since : realNow());
  lab.entered = () => { if (lab.still && lab.virtual === undefined) { lab.virtual = at ?? realNow(); lab.count = 0; } };
  lab.free = () => { lab.freed = { from: lab.virtual, since: realNow() }; lab.virtual = undefined; lab.still = 0; const f = lab.held; lab.held = null; if (f) window.requestAnimationFrame(f); return 1; };
  lab.grab = name => new Promise(done => { lab.wants = c => c.toBlob(async b => { if (!b) return done('this browser gives no picture of the canvas'); await real('/__lab/picture?name=' + name, { method: 'POST', body: b }); done([c.width, c.height, b.size]); }, 'image/png'); });
  window.requestAnimationFrame = f => raf(t => {
    if (lab.virtual !== undefined && lab.count >= lab.still) { lab.held = f; return; }
    if (lab.virtual !== undefined) { lab.virtual += 1000 / 30; lab.count++; at = lab.virtual; } else at = lab.freed ? lab.freed.from + realNow() - lab.freed.since : realNow();
    const a = realNow(); try { f(t); } finally { at = null; } if (lab.on) lab.frames.push([t, a, realNow() - a]);
    if (lab.virtual !== undefined && lab.count === lab.still) { const c = document.querySelector('canvas'); lab.shown = [c.width, c.height]; c.toBlob(b => { lab.last = b; }, 'image/png'); }
    else if (lab.wants) { const w = lab.wants; lab.wants = null; w(document.querySelector('canvas')); }
  });
  lab.send = async name => { await real('/__lab/picture?name=' + name, { method: 'POST', body: lab.last }); return [lab.count, lab.shown, lab.last.size]; };
  lab.time = async ms => { lab.frames.length = 0; lab.on = true; await new Promise(r => setTimeout(r, ms)); lab.on = false; const f = lab.frames.slice(), by = v => { v.sort((a, b) => a - b); const at = p => +(v[Math.min(v.length - 1, Math.floor(v.length * p))] ?? 0).toFixed(1); return { middle: at(.5), p95: at(.95), worst: +(v.at(-1) ?? 0).toFixed(1) }; };
    return { fps: +((f.length - 1) * 1000 / ((f.at(-1)?.[1] ?? 0) - (f[0]?.[1] ?? 0))).toFixed(1), frame: by(f.slice(1).map((x, i) => x[1] - f[i][1])), work: by(f.map(x => x[2])) }; };
  // What the page is given to draw with, how often it complains, and what its textures take.
  const get = HTMLCanvasElement.prototype.getContext, P = WebGL2RenderingContext.prototype;
  HTMLCanvasElement.prototype.getContext = function (kind, ...r) { const c = get.call(this, kind, ...r); if (kind === 'webgl2' && c && document.contains(this)) lab.gl = c; return c; };
  { const per = { 0x8058: 4, 0x8C43: 4, 0x8229: 1, 0x822B: 2, 0x881A: 8, 0x8056: 2, 0x8CAD: 8, 0x8814: 16 }, size = new WeakMap(); let bound = {}, unit = 0; lab.textures = 0; lab.texturePeak = 0;
    const act = P.activeTexture, bind = P.bindTexture, s2 = P.texStorage2D, s3 = P.texStorage3D, del = P.deleteTexture;
    P.activeTexture = function (u) { unit = u; return act.call(this, u); }; P.bindTexture = function (t, x) { bound[unit + ':' + t] = x; return bind.call(this, t, x); };
    const note = (t, l, f, w, h, d) => { const x = bound[unit + ':' + t]; if (!x) return; let n = 0; for (let i = 0; i < l; i++) n += Math.max(1, w >> i) * Math.max(1, h >> i) * d * (per[f] ?? 4); size.set(x, n); lab.textures += n; lab.texturePeak = Math.max(lab.texturePeak, lab.textures); };
    P.texStorage2D = function (t, l, f, w, h) { note(t, l, f, w, h, t === 0x8513 ? 6 : 1); return s2.call(this, t, l, f, w, h); }; P.texStorage3D = function (t, l, f, w, h, d) { note(t, l, f, w, h, d); return s3.call(this, t, l, f, w, h, d); };
    P.deleteTexture = function (x) { const n = size.get(x); if (n) { lab.textures -= n; size.delete(x); } return del.call(this, x); }; }
  for (const k of ['instantiate', 'instantiateStreaming']) { const f = WebAssembly[k]; if (f) WebAssembly[k] = async function (...a) { const r = await f.apply(this, a), i = r.instance ?? r; if (i.exports?.memory) lab.memory = i.exports.memory; lab.at.compiled ??= now(); return r; }; }
  // Sound: which players are made, and what is started.
  const AC = window.AudioContext; if (AC) { window.AudioContext = class extends AC { constructor(...a) { super(...a); lab.audio.push(this); lab.at.audio ??= now(); this.addEventListener('statechange', () => lab.heard.push([now(), 'audio ' + this.state])); } }; const st = AudioBufferSourceNode.prototype.start; AudioBufferSourceNode.prototype.start = function (...a) { lab.starts++; lab.at.sound ??= now(); return st.apply(this, a); }; }
  // What the page hears of the mouse and the keys, and whether the game keeps it from the browser.
  const where = e => e.target === document ? 'document' : e.target?.tagName?.toLowerCase() ?? 'window';
  for (const n of ['pointerdown', 'pointerup', 'pointercancel', 'contextmenu', 'keydown', 'keyup', 'wheel', 'gesturestart', 'gesturechange', 'gestureend', 'dblclick', 'fullscreenchange', 'fullscreenerror', 'blur', 'focus', 'visibilitychange', 'pagehide', 'resize', 'auxclick'])
    addEventListener(n, e => { if ((n === 'blur' || n === 'focus') && e.target !== window) return; setTimeout(() => { if (lab.heard.length < 3000) lab.heard.push([now(), [n, e.key ?? (e.button !== undefined && !/^(wheel|gesture)/.test(n) ? 'button ' + e.button : ''), e.code && e.code !== e.key ? e.code : '', n === 'wheel' ? `y ${+e.deltaY.toFixed(2)} x ${+e.deltaX.toFixed(2)} mode ${e.deltaMode}` : '', e.scale !== undefined && /^gesture/.test(n) ? `scale ${e.scale}` : '', /^pointer(down|up)|contextmenu/.test(n) ? `${Math.round(e.clientX)},${Math.round(e.clientY)}` : '', ['ctrl', 'meta', 'shift', 'alt'].filter(k => e[k + 'Key']).join('+'), /^(pointer|key|wheel|context|gesture|aux)/.test(n) ? (e.defaultPrevented ? 'kept' : 'LET THROUGH') : '', n === 'fullscreenchange' ? !!document.fullscreenElement : '', where(e) === 'canvas' ? '' : 'on ' + where(e)].filter(x => x !== '').join(' ')]); }); }, true);
  addEventListener('pointermove', e => { lab.pointer = [e.clientX, e.clientY, e.pointerType]; }, true);
  document.addEventListener('fullscreenchange', () => lab.heard.push([now(), 'full screen ' + !!document.fullscreenElement]));
  const watch = setInterval(() => { const c = document.querySelector('canvas'), l = document.getElementById('loading'); if (c) lab.at.canvas ??= now(); if (window.gameDownload?.received === window.gameDownload?.total && window.gameDownload) lab.at.arrived ??= now(); if (c && l?.classList.contains('hidden')) { lab.at.menu ??= now(); clearInterval(watch); let n = 0; const f = () => { if (++n === 3) lab.at.drawn ??= now(); if (n < 4) raf(f); }; raf(f); } if (document.getElementById('error-overlay')?.classList.contains('visible')) lab.at.error ??= now(); }, 25);
  // The lab's questions.
  (async () => { for (;;) { try { const r = await real('/__lab/next?id=' + lab.id + '&path=' + encodeURIComponent(location.pathname), { cache: 'no-store' }); if (r.status !== 200) continue; const { id, code } = await r.json(); let value, error; try { value = await (0, eval)(`(async () => (${code}))()`); } catch (e) { error = String(e?.stack ?? e); } await real('/__lab/done', { method: 'POST', body: JSON.stringify({ id, value, error }) }); } catch { await new Promise(r => setTimeout(r, 400)); } } })();
})();
