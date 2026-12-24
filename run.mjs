// node run.mjs <ticks.wasm> map=riverlands seed=77 players=8 ... : what `src/bin/ticks.rs` does, for the simulation as WebAssembly. The words are the same; load=<file> again=200 ticks=1 too.
// Time is the clock on the wall (WebAssembly can't ask for processor time and Node counts its compiler's threads in): use `runs`, whose fastest counts, and a machine with nothing else to do.
import { readFileSync } from 'node:fs'
import { performance } from 'node:perf_hooks'
const [file, ...words] = process.argv.slice(2), opt = (k, usual) => (words.find(w => w.startsWith(k + '=')) ?? `${k}=${usual}`).slice(k.length + 1), num = (k, usual) => Number(opt(k, usual))
const module = new WebAssembly.Module(readFileSync(file)); let wasm
const text = (at, len) => new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, at, len))
const imports = { env: { lab_now: () => performance.now(), lab_panic: (at, len) => { throw new Error(text(at, len)) } } }
// Bevy's crates ask for a few of the browser's things that a tick never uses: whoever calls one is told its name.
for (const { module: from, name, kind } of WebAssembly.Module.imports(module)) if (kind === 'function') (imports[from] ??= {})[name] ??= () => { throw new Error(`${from}.${name} was called`) }
wasm = new WebAssembly.Instance(module, imports).exports
const give = s => { const bytes = new TextEncoder().encode(s), at = wasm.room(bytes.length); new Uint8Array(wasm.memory.buffer, at, bytes.length).set(bytes) }
const say = n => text(wasm.said(), n)
const title = `${opt('map', 'riverlands')} ${opt('seed', 77)} ${opt('players', 8)}x${opt('level', 'hard')} ${opt('victory', 'capital')}`, hash = num('hash', 0)
const timed = () => { const from = performance.now(); wasm.step(); return performance.now() - from }
if (opt('load', '')) {
  const saved = readFileSync(opt('load', ''), 'utf8'); give(words.join(' ')); wasm.begin()
  for (let i = 0; i < num('again', 200); i++) { give(saved); wasm.begin_saved(); for (let t = 0; t < num('ticks', 1); t++) wasm.note(timed(), 0) }
  give(opt('load', '')); process.stdout.write(say(wasm.report(num('slow', 10)))); process.exit()
}
for (let run = 0; run < num('runs', 1); run++) {
  give(words.join(' ')); wasm.begin(); let tick = 0, over = 0
  while (tick < num('minutes', 60) * 1200 && !over) {
    over = wasm.note(timed(), run === 0 ? hash : 0); tick++
    if (run === 0 && (tick % 6000 === 0 || over)) console.log(`HASH ${title} | minute ${String(Math.floor(tick / 1200)).padStart(3)} | ${say(wasm.all())}`)
  }
  if (run === 0) console.log(`END ${title} | ${say(wasm.over())}`)
}
give(title + ' wasm'); process.stdout.write(say(wasm.report(num('slow', 40)))); console.log(`MEMORY ${title} | ${wasm.memory.buffer.byteLength / 2 ** 20} MB`)
if (num('every', 0) === 1) console.log(`EVERY ${title} | ${say(wasm.every())}`)
