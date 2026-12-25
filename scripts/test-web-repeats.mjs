import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

// The browser gets an ES module through wasm-bindgen. Load it as ESM even
// under Node 20 with no package.json.
const code = readFileSync(new URL("../client/src/render/repeats.js", import.meta.url));
const script = "data:text/javascript;base64," + code.toString("base64");
const { leaveOutRepeats, remember } = await import(script);

const [TEXTURE0, TEXTURE_2D, TEXTURE_2D_ARRAY] = [0x84c0, 0x0de1, 0x8c1a];
const [BASE_LEVEL, MAX_LEVEL, MIN_FILTER] = [0x813c, 0x813d, 0x2801];
const [ARRAY_BUFFER, ELEMENT_ARRAY_BUFFER, UNIFORM_BUFFER] = [0x8892, 0x8893, 0x8a11];
const [BLEND, DEPTH_TEST] = [0x0be2, 0x0b71];
const [FRONT, BACK, FRONT_AND_BACK] = [0x0404, 0x0405, 0x0408];

/** WebGL as far as the renderer goes: how it stands whenever something comes of it. */
class Gl {
  calls = [];
  came = [];
  set = { on: {}, buffers: {}, ranges: {}, samplers: {}, textures: {}, arrays: {}, unit: 0 };
  note(what, ...more) { this.came.push(structuredClone([what, ...more])); }
  bound(target) { return this.set.textures[`${this.set.unit} ${target}`]; }
  array(index) { return (this.set.arrays[index] ??= { on: false }); }

  enable(what) { this.set.on[what] = true; }
  disable(what) { this.set.on[what] = false; }
  bindBuffer(target, buffer) { this.set.buffers[target] = buffer; }
  bindBufferRange(target, index, buffer, offset, size) {
    this.set.ranges[`${target} ${index}`] = [buffer, offset, size];
    this.set.buffers[target] = buffer;
  }
  bufferSubData(target, at) { this.note("fill", this.set.buffers[target], at); }
  activeTexture(unit) { this.set.unit = unit - TEXTURE0; }
  bindTexture(target, texture) { this.set.textures[`${this.set.unit} ${target}`] = texture; }
  bindSampler(unit, sampler) { this.set.samplers[unit] = sampler; }
  texParameteri(target, name, value) {
    const texture = this.bound(target);
    if (texture) texture[name] = value;
  }
  texSubImage2D(target, level) { this.note("paint", this.bound(target), level); }
  getParameter() { return this.set.unit; }
  // Always a new one here.
  bindVertexArray() {
    this.set.arrays = {};
    delete this.set.buffers[ELEMENT_ARRAY_BUFFER];
  }
  enableVertexAttribArray(index) { this.array(index).on = true; }
  disableVertexAttribArray(index) { this.array(index).on = false; }
  vertexAttribPointer(index, ...from) {
    this.array(index).from = [this.set.buffers[ARRAY_BUFFER], "float", ...from];
  }
  vertexAttribIPointer(index, ...from) {
    this.array(index).from = [this.set.buffers[ARRAY_BUFFER], "whole", ...from];
  }
  vertexAttribDivisor(index, divisor) { this.array(index).divisor = divisor; }
  blendFunc(from, to) { this.set.blendFuncSeparate = [from, to, from, to]; }
  blendEquation(mode) { this.set.blendEquationSeparate = [mode, mode]; }
  stencilMask(mask) { Gl.prototype.stencilMaskSeparate.call(this, FRONT_AND_BACK, mask); }
}
for (const name of [
  "useProgram", "colorMask", "frontFace", "cullFace", "depthFunc", "depthMask",
  "blendEquationSeparate", "blendFuncSeparate",
]) Gl.prototype[name] = function (...all) { this.set[name] = all; };
for (const name of ["stencilFuncSeparate", "stencilMaskSeparate", "stencilOpSeparate"]) {
  Gl.prototype[name] = function (sides, ...all) {
    if (sides !== BACK) this.set[`${name} front`] = all;
    if (sides !== FRONT) this.set[`${name} back`] = all;
  };
}
for (const name of [
  "texImage2D", "texImage3D", "texStorage2D", "texStorage3D", "texSubImage3D",
  "compressedTexImage2D", "compressedTexImage3D",
  "compressedTexSubImage2D", "compressedTexSubImage3D",
  "copyTexImage2D", "copyTexSubImage2D", "copyTexSubImage3D",
  "generateMipmap", "texParameterf", "getTexParameter",
]) Gl.prototype[name] = Gl.prototype.texSubImage2D;
for (const name of ["drawArrays", "drawElements", "drawArraysInstanced", "drawElementsInstanced"]) {
  Gl.prototype[name] = function (...how) {
    // Which unit was chosen last changes nothing, nor do arrays switched off
    // and buffers bound to be filled.
    const { unit, arrays, buffers, ...rest } = this.set;
    const used = Object.entries(arrays).filter(([, array]) => array.on);
    this.note(name, how, rest, used, buffers[ELEMENT_ARRAY_BUFFER]);
  };
}

/** One that counts what gets through to it. */
function context() {
  const gl = new Gl();
  for (const name of Object.getOwnPropertyNames(Gl.prototype)) {
    if (["constructor", "note", "bound", "array"].includes(name)) continue;
    gl[name] = (...all) => {
      gl.calls.push(name);
      return Gl.prototype[name].apply(gl, all.filter(it => it !== undefined));
    };
  }
  return gl;
}

test("everything is drawn and filled as if every call went through", () => {
  let seed = 11;
  const random = most => {
    seed = (Math.imul(seed, 1103515245) + 12345) & 0x7fffffff;
    return (seed >> 12) % most;
  };
  const pick = from => from[random(from.length)];
  const plain = context();
  const mindful = context();
  remember(mindful);
  // Each context has objects of its own, that change as it is told.
  const objects = Array.from({ length: 6 }, (_, id) => id);
  const own = new Map([plain, mindful].map(gl => [gl, objects.map(id => ({ id }))]));
  const both = (name, ...all) => {
    const [one, two] = [plain, mindful].map(gl =>
      gl[name](...all.map(it => (it?.object === undefined ? it : own.get(gl)[it.object]))));
    if (name.startsWith("get")) assert.deepEqual(one, two);
  };
  const object = () => (random(9) ? { object: random(6) } : null);
  const target = () => pick([TEXTURE_2D, TEXTURE_2D, TEXTURE_2D_ARRAY]);
  const side = () => pick([FRONT, BACK, FRONT_AND_BACK]);
  const buffer = () => pick([ARRAY_BUFFER, ELEMENT_ARRAY_BUFFER, UNIFORM_BUFFER, 0x8f37]);
  const moves = [
    () => random(20) || both("bindVertexArray", object()),
    () => both("useProgram", object()),
    () => both(pick(["enable", "disable"]), pick([BLEND, DEPTH_TEST])),
    () => both("blendFuncSeparate", random(2), 1, random(2), 1),
    () => both("blendFunc", random(2), 1),
    () => both("blendEquationSeparate", random(2), random(2)),
    () => both("blendEquation", random(2)),
    () => both("colorMask", ...[0, 1, 2, 3].map(() => random(3) > 0)),
    () => both(pick(["depthFunc", "depthMask", "frontFace", "cullFace"]), random(2)),
    () => both("stencilFuncSeparate", side(), 519, random(2), 255),
    () => both("stencilMaskSeparate", side(), random(2)),
    () => both("stencilMask", random(2)),
    () => both("stencilOpSeparate", side(), random(2), 0, 0),
    () => both("bindBuffer", buffer(), object()),
    () => both("bindBufferRange", UNIFORM_BUFFER, random(3), { object: random(2) }, 256 * random(2), 64),
    () => {
      const filled = buffer();
      both("bindBuffer", filled, object());
      both("bufferSubData", filled, random(9));
    },
    () => both("activeTexture", TEXTURE0 + random(3)),
    () => both("bindTexture", target(), object()),
    () => both("texParameteri", target(), pick([BASE_LEVEL, MAX_LEVEL, MIN_FILTER]), random(2)),
    () => both("texSubImage2D", target(), random(3)),
    () => both("getParameter"),
    () => both("bindSampler", random(3), object()),
    () => both(pick(["enableVertexAttribArray", "disableVertexAttribArray"]), random(4)),
    () => both("vertexAttribPointer", random(4), 1 + random(2), 5126, false, 16, 8 * random(2)),
    () => both("vertexAttribIPointer", random(4), 1 + random(2), 5125, 16, 8 * random(2)),
    () => both("vertexAttribDivisor", random(4), random(2)),
    () => both(pick(["drawElementsInstanced", "drawArraysInstanced", "drawArrays"]), 4, random(9), 5123),
  ];
  for (let n = 0; n < 60_000; n++) pick(moves)();
  assert.equal(mindful.came.length, plain.came.length);
  assert.ok(plain.came.length > 4000);
  plain.came.forEach((expected, n) => assert.deepEqual(mindful.came[n], expected, `${n}`));
  assert.ok(mindful.calls.length < plain.calls.length);
});

/** All that the renderer asks for to draw one thing. */
function draw(gl, { program, picture, numbers, keeps = false }) {
  for (const index of [0, 1]) gl.disableVertexAttribArray(index);
  gl.useProgram(program);
  gl.depthFunc(518);
  gl.depthMask(false);
  gl.stencilFuncSeparate(FRONT_AND_BACK, 519, 0, 0);
  gl.stencilMaskSeparate(FRONT_AND_BACK, 0);
  gl.stencilOpSeparate(FRONT_AND_BACK, 7680, 7680, 7680);
  gl.enable(DEPTH_TEST);
  gl.disable(0x0b90);
  gl.colorMask(true, true, true, true);
  gl.enable(BLEND);
  gl.blendEquationSeparate(32774, 32774);
  gl.blendFuncSeparate(770, 771, keeps ? 0 : 1, 771);
  for (const index of [0, 1]) {
    gl.bindBuffer(ARRAY_BUFFER, "corners");
    gl.enableVertexAttribArray(index);
    gl.vertexAttribPointer(index, 2, 5126, true, 16, 8 * index);
    gl.vertexAttribDivisor(index, 0);
  }
  gl.bindBufferRange(UNIFORM_BUFFER, 0, "view", 0, 512);
  gl.bindBufferRange(UNIFORM_BUFFER, 4, numbers, 0, 96);
  gl.activeTexture(TEXTURE0);
  gl.bindTexture(TEXTURE_2D, "colours");
  gl.activeTexture(TEXTURE0 + 5);
  gl.bindTexture(TEXTURE_2D, picture);
  gl.texParameteri(TEXTURE_2D, BASE_LEVEL, 0);
  gl.texParameteri(TEXTURE_2D, MAX_LEVEL, 0);
  gl.bindSampler(5, "smooth");
  gl.drawElementsInstanced(4, 6, 5123, 0, 1);
}

test("the next thing costs no more than what is different about it", () => {
  const gl = context();
  remember(gl);
  const [house, tree] = [{ id: "house" }, { id: "tree" }];
  const passed = thing => {
    gl.calls = [];
    draw(gl, thing);
    return gl.calls;
  };
  const first = { program: "sprite", picture: house, numbers: "one" };
  assert.ok(passed(first).length > 20);
  assert.deepEqual(passed(first), ["drawElementsInstanced"]);
  assert.deepEqual(passed({ ...first, keeps: true }), ["blendFuncSeparate", "drawElementsInstanced"]);
  assert.deepEqual(passed({ program: "wind", picture: tree, numbers: "two", keeps: true }), [
    "useProgram", "bindBufferRange", "bindTexture", "texParameteri", "texParameteri", "drawElementsInstanced",
  ]);
  // A texture has kept its levels.
  assert.deepEqual(passed({ ...first, keeps: true }), [
    "useProgram", "bindBufferRange", "bindTexture", "drawElementsInstanced",
  ]);
});

test("each WebGL 2 context of the page remembers for itself", () => {
  const made = { one: context(), two: context(), flat: context() };
  globalThis.HTMLCanvasElement = class {
    constructor(name) { this.name = name; }
    getContext(kind, options) {
      assert.deepEqual(options, { antialias: false });
      return kind === "webgl" ? null : made[this.name];
    }
  };
  leaveOutRepeats();
  const get = (name, kind = "webgl2") =>
    new HTMLCanvasElement(name).getContext(kind, { antialias: false });
  assert.equal(get("one", "webgl"), null);
  const [one, two, flat] = [get("one"), get("two"), get("flat", "2d")];
  // Asked for again, it is the same one.
  assert.equal(get("one"), one);
  for (const gl of [one, two, flat, one, two, flat]) gl.useProgram("sprite");
  assert.deepEqual([one, two, flat].map(gl => gl.calls.length), [1, 1, 2]);
});
