// What is done in the browser, part by part. Places are for a page 1440 by 900 unless they are counted from its middle.
import fs from 'node:fs'; import path from 'node:path';
const QUIET = '(share_usage: false, tutorial_offered: true, show_tips: false, show_hints: false, match_history: false, autosave: false, edge_pan: false, tutorial_done: ["basics", "empire"])';
const inner = t => t.js('[innerWidth, innerHeight]');
// Where the buttons are in a page of any size, as the game lays them out: Play Game in the menu, Load Game on the screen after it, Load under the list of saves.
const spots = (w, h) => { const s = Math.min((w - 20) / 994, Math.max(.65, Math.min(1, (h - 26) / 690))), l = Math.min(Math.max(.88, Math.min(1, (h - 30) / 660)), (w - 24) / 930); return { play: [212 * h / 900, 411 * h / 900], list: [w / 2 + 387 * s, h / 2 - Math.min(h - 26, 690 * s) / 2 + 49 * s], load: [w / 2 + 350 * l, h / 2 + 164 * l] }; };
// The late battle, by the menus.
async function late(t, o = {}) { const save = fs.readFileSync(path.join(t.scenes, 'battle.save'), 'utf8'); await t.fresh({ nofull: true, save, set: QUIET, what: 'for the late battle', ...o }); const [w, h] = await inner(t), at = spots(w, h); const look = n => o.look ? t.js(`__lab.grab('${o.look}-${n}')`) : null;
  await t.click(...at.play); await t.sleep(900); await look('setup'); await t.click(...at.list); await t.sleep(900); await look('list'); if (o.still) await t.js(`(__lab.still = ${o.still}, 1)`); await t.click(...at.load); for (let i = 0; i < 80 && !await t.inMatch(); i++) await t.sleep(250); return t.inMatch(); }
// The page as it is live, or as the branch has it: its script and the picture helpers.
const pageOf = (t, fixed) => { t.fix(fixed); t.swap(fixed ? /pictures\/helpers\.js$/ : null, path.join(t.dir, 'helpers-new.js')); t.say(fixed ? '-- the page of the branch' : '-- the page as it is'); return fixed ? 'new' : 'old'; };
export default {
  // One click on Quick Battle, the first of the visit: does the match begin, does the sound, and who unpacks the pictures?
  async first(t) {
    for (const fixed of [false, true]) { const n = pageOf(t, fixed); await t.fresh({ set: QUIET, what: 'for the first click' }); const [, h] = await inner(t); await t.heard('before'); await t.click(...t.Q(h)); await t.sleep(2500);
      const s = await t.state(); t.say(`  one click: match ${await t.inMatch()}, full screen ${s.full}, sound ${s.sound.join(' ') || 'none'}, clips begun ${s.starts}`); await t.heard('the click'); await t.shot('first-' + n); await t.sleep(3500); const l = await t.state(); t.say(`  six seconds after it: match ${await t.inMatch()}, sound ${l.sound.join(' ')}, clips begun ${l.starts}`); await t.odd(); }
    pageOf(t, false);
  },
  // Two fingers spread on a Mac's trackpad, over a match.
  async pinch(t) {
    for (const fixed of [false, true]) { const n = pageOf(t, fixed); if (!await t.battle({ set: QUIET })) continue; await t.sleep(3000); const [w, h] = await inner(t); await t.move(w / 2, h / 2); await t.heard('before'); await t.js(`__lab.grab('pinch-${n}-before')`);
      await t.tell('pinch 0 1'); for (let i = 0; i < 12; i++) { await t.sleep(16); await t.tell('pinch 0.04 2'); } await t.tell('pinch 0 4'); await t.sleep(700); await t.heard('pinch'); await t.shot('pinch-' + n); await t.js(`__lab.grab('pinch-${n}-after')`); await t.js(`(__lab.pointer = null, 1)`); await t.move(w / 2 + 100, h / 2 + 50); await t.sleep(200); t.say('  the pointer at', [w / 2 + 100, h / 2 + 50], 'is heard at', await t.js('__lab.pointer')); await t.press('Meta', 'Digit0'); }
    pageOf(t, false);
  },
  // Is anything of WebGL to be seen in this browser on this machine, and is it the game's picture that is missing or the showing of it?
  async blank(t) {
    await t.goto('/__lab/gl'); await t.sleep(900); t.say('plain WebGL page:', await t.js('__plain')); await t.shot('plain-gl');
    await t.fresh({ nofull: true, set: QUIET, what: 'the menu again' }); t.say('the canvas:', await t.js(`(() => { const c = document.querySelector('canvas'), r = c.getBoundingClientRect(), s = getComputedStyle(c), g = __lab.gl, a = document.elementFromPoint(innerWidth / 2, innerHeight / 2); return { size: [c.width, c.height], at: [r.x, r.y, r.width, r.height], shown: [s.display, s.visibility, s.opacity, s.position, s.zIndex], over: a?.tagName + '#' + a?.id, with: g?.getContextAttributes(), lost: g?.isContextLost(), buffer: [g?.drawingBufferWidth, g?.drawingBufferHeight] }; })()`));
    t.say('taken from it:', await t.js(`__lab.grab('canvas-menu')`)); await t.shot('menu-on-screen');
  },
  // The same moment of the same late battle in several builds: folders in builds/, "main" twice to see how far two runs of one build are apart.
  async draws(t) {
    for (const [n, build] of [['main', 'main'], ['main-again', 'main'], ['repeats', 'repeats'], ['bars', 'bars']]) { t.lay(path.resolve('builds', build)); const heard = t.said.length; t.say('--', n); if (!await late(t, { still: 600, look: n === 'main' ? 'step' : '' })) { t.say('  NOT OPENED'); await t.js(`(__lab.still = 0, __lab.grab('${n}-not-opened'))`); continue; }
      let c = 0; for (let i = 0; i < 400; i++) { c = await t.js('[__lab.count, !!__lab.held && !!__lab.last]'); if (c[1]) break; await t.sleep(250); } t.say('  still after', c, 'kept', await t.js(`__lab.send('late-${n}')`)); await t.shot('late-' + n);
      await t.js('__lab.free()'); await t.sleep(700); t.say('  frames:', await t.js('__lab.time(4000)', 30000), 'WebGL error', await t.js('__lab.gl.getError()')); await t.odd(); const l = t.said.slice(heard).filter(x => !/^(info|debug)/.test(x)); if (t.name === 'firefox') t.say('  Firefox itself says:', l.length ? [...new Set(l)].slice(0, 12) : 'nothing'); }
    t.lay(null);
  },
  async start(t) {
    t.say('frames in the menu:', await t.js('__lab.time(3000)', 20000)); await t.odd(); t.say('  memory', t.memory(), await t.inPage());
    await t.goto('/__lab/blank'); let at = Date.now(); await t.goto('/play/'); await t.menu('second visit, same window', at); await t.sleep(2000);
    await t.quit(); at = Date.now(); await t.launch('/play/'); await t.menu('second visit, browser closed in between', at); await t.sleep(1500); t.say('size', await t.size()); await t.calibrate();
  },
  // Mouse, wheel, trackpad and keys in a match, with the page of the branch. What the game made of it is read from its own save.
  async hands(t) {
    pageOf(t, true); await t.fresh({ set: QUIET, what: 'for the controls' }); await full(t); if (!await t.inMatch()) { t.say('  NO MATCH'); return; }
    let [w, h] = await inner(t); const citizen = [w / 2 - 224, h - 560], ground = (x, y) => [w / 2 + x, h - 420 + y]; const cmd = t.OS === 'darwin' ? 'Meta' : 'Control'; t.say('  frames in a new match:', await t.js('__lab.time(4000)', 30000), 'page', [w, h], '  memory', t.memory(), await t.inPage());
    const did = async (what, f, wait = 300, look = false) => { await f(); await t.sleep(wait); const heard = await t.heard(what), s = await t.state(), menu = heard.some(([, e]) => /^pointerdown button 2/.test(e)) && !heard.some(([, e]) => /^contextmenu/.test(e)); if (look || menu || !s.focus || s.seen !== 'visible') await t.shot(what.replace(/\W+/g, '-')); if (menu) { t.say('  THE BROWSER KEPT THE RIGHT CLICK FOR ITSELF:', what); await t.press('Escape'); await t.sleep(300); } if (!s.focus || s.seen !== 'visible') { t.say('  NOT IN FRONT after', what, s); await t.click(...ground(320, 60)); await t.sleep(400); } };
    const saved = async what => { await t.press('Escape'); await t.sleep(700); await t.click(w / 2, h / 2 - 24); await t.sleep(700); await t.press('Escape'); await t.sleep(400); t.say('  the save says,', what + ':', await t.savedView()); await t.js('(__lab.heard.length = 0, 1)'); };
    await t.heard('before'); await did('click a citizen', () => t.click(...citizen), 300, true); await saved('one click'); await did('double click a citizen', () => t.double(...citizen), 400, true); await did(cmd + '+1', () => t.press(cmd, 'Digit1')); await saved('double click, group 1');
    await did('click the ground', () => t.click(...ground(260, 0))); await did('ctrl click a citizen', () => t.click(...citizen, 'left', 'Control')); await saved('ctrl click'); if (t.OS === 'darwin') { await did('click the ground', () => t.click(...ground(260, 0))); await did('cmd click a citizen', () => t.click(...citizen, 'left', 'Meta')); await saved('cmd click'); }
    await did('drag a box', () => t.drag(w / 2 - 330, h - 680, w / 2 - 40, h - 500, 'left')); await did('right click', () => t.click(...ground(150, 60), 'right'), 300, true); await did('shift right click', () => t.click(...ground(250, -40), 'right', 'Shift'), 500, true); await did(cmd + ' right click', () => t.click(...ground(200, 0), 'right', cmd), 400);
    await did('wheel in 3', () => t.wheel(3)); await saved('three notches in'); await did('wheel out 3', () => t.wheel(-3));
    for (const k of [['KeyW'], ['Digit1'], ['Shift', 'Digit1'], [cmd, 'Digit2'], ['Space'], ['Tab'], ['Backspace'], ['Slash'], ['Quote'], ['F1'], ['F3'], ['F3'], ['F6'], ['F7'], ['F10'], ['Alt'], ['KeyA'], ['Alt'], ['Backquote'], ['Backquote'], ['ArrowLeft'], ['Home'], ['Enter']]) await did('key ' + k.join('+'), () => t.press(...k), 150);
    await t.shot('hands-end'); await t.odd(); pageOf(t, false);
  },
  // Esc in full screen, with the page as it is live and as the branch has it.
  async esc(t) {
    for (const fixed of [false, true]) { pageOf(t, fixed); await t.fresh({ set: QUIET, what: 'for Esc' }); await full(t); const kept = () => t.js(`({ full: !!document.fullscreenElement, marked: document.documentElement.hasAttribute('data-esc-kept'), size: [innerWidth, innerHeight] })`); const n = fixed ? 'new' : 'old';
      t.say('  full screen:', await kept()); if (!(await kept()).full) { await t.shot('esc-no-full-' + n); continue; } await t.heard('before Esc');
      await t.press('Escape'); await t.sleep(1800); t.say('  one Esc:', await kept()); await t.heard('one Esc'); await t.shot('esc-one-' + n); if (!(await kept()).full) continue;
      await t.press('Escape'); await t.sleep(1800); t.say('  another, two seconds later:', await kept()); await t.shot('esc-two-' + n);
      await t.press('Escape'); await t.sleep(250); await t.press('Escape'); await t.sleep(1800); t.say('  twice within a second:', await kept()); await t.heard('twice'); await t.shot('esc-twice-' + n);
      const [w, h] = await inner(t); await t.calibrate(); if (!(await kept()).full) { t.fix(fixed); await t.fresh({ set: QUIET, what: 'for a long Esc' }); await full(t); t.say('  full screen:', await kept()); }
      await t.key('Escape', true); for (let i = 0; i < 10; i++) { await t.sleep(250); if (t.OS !== 'linux') await t.key('Escape', true); } await t.key('Escape', false); await t.sleep(1800); t.say('  held for two and a half seconds:', await kept()); await t.heard('held'); await t.shot('esc-held-' + n); }
    pageOf(t, false);
  },
  // Saving into the browser's own store, and what a player is told when that is full.
  async storage(t) {
    if (!await t.battle({ set: QUIET })) return; await t.sleep(5000); const [w, h] = await inner(t); const quick = async n => { await t.press('Escape'); await t.sleep(900); await t.click(w / 2, h / 2 - 24); await t.sleep(900); await t.shot('save-' + n); await t.press('Escape'); await t.sleep(700); };
    await quick('with-room'); t.say('  saved with room:', await t.savedView());
    t.say('  room for', await t.js(`(() => { let n = 0, size = 1 << 20; while (size >= 64) { try { localStorage.setItem('fill-' + n, 'x'.repeat(size)); n++; } catch (e) { window.__full = String(e); size >>= 1; } } let all = 0; for (let i = 0; i < localStorage.length; i++) { const k = localStorage.key(i); all += k.length + localStorage.getItem(k).length; } return { characters: all, refused: window.__full, quota: 0 }; })()`), 'of', await t.js('navigator.storage?.estimate?.().then(e => ({ quota: e.quota, usage: e.usage }))').catch(String));
    const was = await t.js(`localStorage.getItem('rise-rts.save.quick-save')?.length`); await t.js(`(localStorage.removeItem('rise-rts.save.quick-save'), localStorage.setItem('fill-last', 'x'.repeat(${Math.max(0, (was ?? 0) - 200)})), 1)`).catch(e => t.say('  ', String(e).slice(0, 200)));
    await quick('when-full'); t.say('  saved when full:', await t.savedView()); t.say('  still running:', await t.js('__lab.time(2000)', 20000)); await t.odd();
    await t.js(`(Object.keys(localStorage).filter(k => k.startsWith('fill-')).forEach(k => localStorage.removeItem(k)), 1)`); await quick('after-clearing'); t.say('  saved after clearing:', await t.savedView()); t.say('  kept for good:', await t.js('navigator.storage?.persisted?.()').catch(String));
  },
  // The browser takes the graphics away in the middle of a match.
  async graphics(t) {
    if (!await t.battle({ set: QUIET })) return; await t.sleep(5000); const state = () => t.js(`({ told: document.getElementById('error-overlay').classList.contains('visible') ? document.getElementById('error-content').innerText.replace(/\\s+/g, ' ') : null, saves: Object.keys(localStorage).filter(k => k.includes('save')) })`);
    t.say('  ', await t.js(`(() => { const x = __lab.gl?.getExtension('WEBGL_lose_context'); if (!x) return 'no way to lose them'; x.loseContext(); return 'graphics taken away'; })()`)); await t.sleep(3500); t.say('  ', await state()); await t.shot('graphics-lost');
    await t.goto('/__lab/blank'); await t.goto('/play/'); await t.menu('opened again after that', Date.now()); await t.sleep(2500); await t.size(); await t.calibrate(); const [w, h] = await inner(t), at = spots(w, h); await t.click(...at.play); await t.sleep(900); await t.click(...at.list); await t.sleep(900); await t.shot('rescued-listed'); await t.click(...at.load); await t.sleep(5000); t.say('  carried on:', await t.inMatch()); await t.shot('rescued');
  },
  // Ten minutes of a match against one opponent, left alone.
  async long(t) {
    if (!await t.battle({ set: '(share_usage: false, tutorial_offered: true, show_tips: false, show_hints: false, match_history: false, edge_pan: false, tutorial_done: ["basics", "empire"])' })) return; await t.sleep(10000);
    for (let i = 0; i <= 10; i++) { t.say(`  minute ${i}:`, t.memory(), await t.inPage(), await t.js('__lab.time(3000)', 30000), 'autosaves', await t.js(`Object.keys(localStorage).filter(k => k.includes('save.')).length`)); if (i % 5 === 0) await t.shot('minute-' + i); if (i < 10) await t.sleep(54000); } await t.odd();
  },
};
// A match, entered by a click that also asks for full screen.
async function full(t) { let [, h] = await t.js('[innerWidth, innerHeight]'); await t.click(...t.Q(h)); await t.sleep(3500); for (let i = 0; i < 2 && !await t.inMatch(); i++) { await t.calibrate(); [, h] = await t.js('[innerWidth, innerHeight]'); await t.click(...t.Q(h)); await t.sleep(3500); } await t.sleep(7000); await t.calibrate(); }
