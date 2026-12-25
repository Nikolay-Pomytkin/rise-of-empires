// Leaves out what tells WebGL something it knows already.
//
// To draw the next thing, the renderer (wgpu) sets all that goes with it: its
// program, how it blends, where its corners come from, its pictures. Most of
// that is still as the last thing left it. Yet the browser checks every such
// call and hands it on to the process that draws, and a late battle makes
// thousands a frame. So a context remembers what it was told last.
//
// What isn't listed here goes through as it is. An object that was deleted is
// no exception: nothing can ask for it again.

const TEXTURE0 = 0x84c0;
const TEXTURE_BASE_LEVEL = 0x813c;
const TEXTURE_MAX_LEVEL = 0x813d;
const ARRAY_BUFFER = 0x8892;
const ELEMENT_ARRAY_BUFFER = 0x8893;
const UNIFORM_BUFFER = 0x8a11;
const FRONT_AND_BACK = 0x0408;

// Settings that nothing else changes.
const SETTINGS = [
  "useProgram", "colorMask", "frontFace", "cullFace", "depthFunc", "depthMask",
  "blendEquationSeparate", "blendFuncSeparate",
  "stencilFuncSeparate", "stencilMaskSeparate", "stencilOpSeparate",
];

// What is meant for the texture unit chosen last, `bindTexture` and
// `texParameteri` aside.
const ON_UNIT = [
  "texImage2D", "texImage3D", "texStorage2D", "texStorage3D", "texSubImage2D", "texSubImage3D",
  "compressedTexImage2D", "compressedTexImage3D",
  "compressedTexSubImage2D", "compressedTexSubImage3D",
  "copyTexImage2D", "copyTexSubImage2D", "copyTexSubImage3D",
  "generateMipmap", "texParameterf", "getTexParameter", "getParameter",
];

const DRAWS = ["drawArrays", "drawElements", "drawArraysInstanced", "drawElementsInstanced"];

// Every WebGL 2 context that the page makes from now on does so.
export function leaveOutRepeats() {
  const getContext = HTMLCanvasElement.prototype.getContext;
  const seen = new WeakSet();
  HTMLCanvasElement.prototype.getContext = function (kind, options) {
    const context = getContext.call(this, kind, options);
    if (kind === "webgl2" && context && !seen.has(context)) {
      seen.add(context);
      remember(context);
    }
    return context;
  };
}

// `gl` as it was made: nothing set yet.
export function remember(gl) {
  const tell = name => gl[name].bind(gl);

  for (const name of SETTINGS) {
    const set = tell(name);
    let a, b, c, d;
    gl[name] = (w, x, y, z) => {
      if (w === a && x === b && y === c && z === d) return;
      a = w;
      b = x;
      c = y;
      d = z;
      set(w, x, y, z);
    };
  }
  gl.blendEquation = mode => gl.blendEquationSeparate(mode, mode);
  gl.blendFunc = (from, to) => gl.blendFuncSeparate(from, to, from, to);
  gl.stencilMask = mask => gl.stencilMaskSeparate(FRONT_AND_BACK, mask);

  const enable = tell("enable");
  const disable = tell("disable");
  const on = new Map();
  gl.enable = what => {
    if (on.get(what) === true) return;
    on.set(what, true);
    enable(what);
  };
  gl.disable = what => {
    if (on.get(what) === false) return;
    on.set(what, false);
    disable(what);
  };

  const bindBuffer = tell("bindBuffer");
  const buffers = new Map();
  gl.bindBuffer = (target, buffer) => {
    if (buffers.get(target) === buffer) return;
    buffers.set(target, buffer);
    bindBuffer(target, buffer);
  };
  // It binds the buffer to the target as well. The renderer never counts on
  // that: what it is about to fill, it binds.
  const bindBufferRange = tell("bindBufferRange");
  const ranges = [];
  gl.bindBufferRange = (target, index, buffer, offset, size) => {
    if (target === UNIFORM_BUFFER) {
      const range = (ranges[index] ??= {});
      if (range.buffer === buffer && range.offset === offset && range.size === size) return;
      range.buffer = buffer;
      range.offset = offset;
      range.size = size;
    }
    buffers.set(target, buffer);
    bindBufferRange(target, index, buffer, offset, size);
  };

  // Units are chosen all the time, and there is seldom anything to do there.
  const activeTexture = tell("activeTexture");
  let unit = 0;
  let told = 0;
  const go = () => {
    if (told === unit) return;
    told = unit;
    activeTexture(TEXTURE0 + unit);
  };
  gl.activeTexture = which => {
    unit = which - TEXTURE0;
  };
  for (const name of ON_UNIT) {
    const call = tell(name);
    gl[name] = (...all) => {
      go();
      return call(...all);
    };
  }
  const bindTexture = tell("bindTexture");
  const textures = [];
  gl.bindTexture = (target, texture) => {
    const here = (textures[unit] ??= new Map());
    if (here.get(target) === texture) return;
    here.set(target, texture);
    go();
    bindTexture(target, texture);
  };
  // A texture keeps its levels wherever it is bound.
  const texParameteri = tell("texParameteri");
  const levels = new WeakMap();
  gl.texParameteri = (target, name, value) => {
    const texture = textures[unit]?.get(target);
    if (texture && (name === TEXTURE_BASE_LEVEL || name === TEXTURE_MAX_LEVEL)) {
      let its = levels.get(texture);
      if (!its) levels.set(texture, (its = {}));
      const level = name === TEXTURE_BASE_LEVEL ? "base" : "max";
      if (its[level] === value) return;
      its[level] = value;
    }
    go();
    texParameteri(target, name, value);
  };
  const bindSampler = tell("bindSampler");
  const samplers = [];
  gl.bindSampler = (on, sampler) => {
    if (samplers[on] === sampler) return;
    samplers[on] = sampler;
    bindSampler(on, sampler);
  };

  // Where each number of a corner comes from.
  const vertexAttribPointer = tell("vertexAttribPointer");
  const vertexAttribIPointer = tell("vertexAttribIPointer");
  const vertexAttribDivisor = tell("vertexAttribDivisor");
  let sources = [];
  gl.vertexAttribPointer = (index, size, type, normalized, stride, offset) => {
    const source = (sources[index] ??= {});
    const buffer = buffers.get(ARRAY_BUFFER);
    if (
      source.buffer === buffer && source.offset === offset && source.stride === stride &&
      source.size === size && source.type === type && source.normalized === normalized
    ) return;
    source.buffer = buffer;
    source.offset = offset;
    source.stride = stride;
    source.size = size;
    source.type = type;
    source.normalized = normalized;
    vertexAttribPointer(index, size, type, normalized, stride, offset);
  };
  gl.vertexAttribIPointer = (index, size, type, stride, offset) => {
    if (sources[index]) sources[index].buffer = undefined;
    vertexAttribIPointer(index, size, type, stride, offset);
  };
  gl.vertexAttribDivisor = (index, divisor) => {
    const source = (sources[index] ??= {});
    if (source.divisor === divisor) return;
    source.divisor = divisor;
    vertexAttribDivisor(index, divisor);
  };
  // The renderer switches them all off and on again in between. Only what
  // comes of it matters, once something is drawn. A bit for each.
  const enableArray = tell("enableVertexAttribArray");
  const disableArray = tell("disableVertexAttribArray");
  let wanted = 0;
  let live = 0;
  const switchArrays = () => {
    for (let index = 0, change = wanted ^ live; change; index++, change >>>= 1) {
      if (change & 1) (wanted & (1 << index) ? enableArray : disableArray)(index);
    }
    live = wanted;
  };
  gl.enableVertexAttribArray = index => {
    wanted |= 1 << index;
  };
  gl.disableVertexAttribArray = index => {
    wanted &= ~(1 << index);
  };
  for (const name of DRAWS) {
    const draw = tell(name);
    gl[name] = (...all) => {
      if (wanted !== live) switchArrays();
      draw(...all);
    };
  }
  // All of these belong to it. The renderer makes one, and none again that it
  // had bound before.
  const bindVertexArray = tell("bindVertexArray");
  gl.bindVertexArray = array => {
    bindVertexArray(array);
    sources = [];
    buffers.delete(ELEMENT_ARRAY_BUFFER);
    wanted = 0;
    live = 0;
  };
}
