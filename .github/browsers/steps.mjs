// What is done in the browser, part by part. Places are for a page 1440 by 900 unless they are counted from its middle.
import fs from 'node:fs'; import path from 'node:path';
const QUIET = '(share_usage: false, tutorial_offered: true, show_tips: false, show_hints: false, match_history: false, autosave: false, edge_pan: false, tutorial_done: ["basics", "empire"])';
const inner = t => t.js('[innerWidth, innerHeight]');
export default {
  async start(t) {
    t.say('frames in the menu:', await t.js('__lab.time(5000)', 20000)); await t.odd(); t.say('  memory', t.memory(), await t.inPage());
    await t.goto('/__lab/blank'); let at = Date.now(); await t.goto('/play/'); await t.menu('second visit, same window', at); await t.sleep(2000);
    await t.quit(); at = Date.now(); await t.launch('/play/'); await t.menu('second visit, browser closed in between', at); await t.sleep(1500); t.say('size', await t.size()); await t.calibrate();
  },
  async play(t) {
    await t.fresh({ what: 'for a match' }); let [w, h] = await inner(t); await t.heard('before the click'); await t.click(...t.Q(h)); let last = 0;
    for (const ms of [250, 800, 1800, 3500]) { await t.sleep(ms - last); last = ms; t.say(`  ${ms} ms after the first click:`, await t.state(), 'match', await t.inMatch()); }
    await t.heard('the first click'); await t.shot('first-click');
    for (let i = 2; i <= 3 && !await t.inMatch(); i++) { await t.calibrate(); [w, h] = await inner(t); await t.click(...t.Q(h)); await t.sleep(3500); t.say(`  click ${i}:`, 'match', await t.inMatch(), await t.state()); await t.shot('click-' + i); }
    await t.sleep(12000); t.say('page', await t.calibrate()); await t.heard('while it opened'); [w, h] = await inner(t); const c = (x, y) => [w / 2 + x, h / 2 + y]; await t.move(...c(200, 200)); await t.shot('match');
    t.say('sound', await t.js('({ state: __lab.audio.map(a => a.state), started: __lab.starts, first: __lab.at.sound, made: __lab.at.audio })')); t.say('frames in a new match:', await t.js('__lab.time(8000)', 30000)); t.say('  memory', t.memory(), await t.inPage()); await t.odd();
    const did = async (what, f, wait = 600) => { await f(); await t.sleep(wait); await t.heard(what); await t.shot(what.replace(/\W+/g, '-')); const s = await t.state(); if (!s.focus || s.seen !== 'visible') { t.say('  NOT IN FRONT after', what, s); await t.click(...c(300, 330)); await t.sleep(500); } };
    await did('click a citizen', () => t.click(...c(-224, -110))); await did('right click', () => t.click(...c(150, 120), 'right'), 350);
    await did('drag a box', () => t.drag(...c(-420, -300), ...c(120, 60), 'left', () => t.shot('box'))); await did('right drag', () => t.drag(...c(100, 100), ...c(250, 180), 'right'));
    await did('double click', () => t.double(...c(-160, -143))); await did('ctrl click', () => t.click(...c(-160, -143), 'left', 'Control')); if (t.OS === 'darwin') await did('cmd click', () => t.click(...c(-160, -143), 'left', 'Meta')); await did('shift right click', () => t.click(...c(260, -60), 'right', 'Shift'));
    await did('wheel in 3', () => t.wheel(3)); await did('wheel out 6', () => t.wheel(-6)); await did('wheel in again', () => t.wheel(3));
    if (t.OS === 'darwin') { const pad = async (dy, dx) => { await t.tell(`pad ${dy} ${dx} 1`); for (let i = 0; i < 12; i++) { await t.sleep(16); await t.tell(`pad ${dy} ${dx} 2`); } await t.tell('pad 0 0 4'); }; await did('trackpad up', () => pad(12, 0)); await did('trackpad down', () => pad(-12, 0)); await did('trackpad sideways', () => pad(0, 25)); await did('trackpad pinch', async () => { await t.tell('pinch 0 1'); for (let i = 0; i < 12; i++) { await t.sleep(16); await t.tell('pinch 0.04 2'); } await t.tell('pinch 0 4'); }); }
    const cmd = t.OS === 'darwin' ? 'Meta' : 'Control';
    for (const k of [['KeyD'], ['KeyW'], ['Digit2'], [cmd, 'Digit1'], ['Digit1'], ['Shift', 'Digit1'], ['Control', 'Digit2'], ['Space'], ['Tab'], ['Backspace'], ['Slash'], ['Quote'], ['F3'], ['F3'], ['F1'], ['F6'], ['F7'], ['F10'], ['Alt'], ['KeyG'], ['KeyG'], ['Backquote'], ['Backquote'], ['ArrowLeft'], ['Home'], ['Minus'], ['Enter']]) await did('key ' + k.join('+'), () => t.press(...k), 450);
    await did('hold D', async () => { await t.key('KeyD', true); await t.sleep(700); await t.key('KeyD', false); });
    await did('Escape', () => t.press('Escape'), 1500); t.say('  ', await t.state()); await t.calibrate(); await did('Escape again', () => t.press('Escape'), 1500); t.say('  ', await t.state()); await t.odd();
  },
  async late(t) {
    const save = fs.readFileSync(path.join(t.scenes, 'battle.save'), 'utf8'); await t.fresh({ nofull: true, save, set: QUIET, what: 'for the late battle' }); const [w, h] = await inner(t), k = h / 900;
    await t.click(212 * k, 411 * k); await t.sleep(1500); await t.shot('play-game'); await t.click(w / 2 + 387 * k, 155 * k); await t.sleep(1500); await t.shot('load'); await t.click(w / 2 + 350 * k, 614 * k); const at = Date.now(); for (let i = 0; i < 240 && !await t.inMatch(); i++) await t.sleep(250); t.say('late battle opened:', await t.inMatch(), ((Date.now() - at) / 1000).toFixed(1) + ' s');
    await t.sleep(20000); await t.move(w / 2 + 330, h / 2 + 70); await t.shot('late'); t.say('frames in the late battle:', await t.js('__lab.time(8000)', 60000)); t.say('  memory', t.memory(), await t.inPage()); await t.odd();
  },
};
