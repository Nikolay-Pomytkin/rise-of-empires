// Winit 0.30.13's handle_unload borrows the runner even if Firefox is
// already inside it. A discarded page needs no further calls into Wasm.
// Preserve synchronous suspension and resumption for the back/forward
// cache. The game's own pagehide beacon stays independent (index.html).
//
// Bevy's spawn_app synchronously registers Winit's two page transition
// listeners in order, with no options (web_sys::on_page_transition).
// Only match wasm-bindgen closures, leaving ordinary JS listeners alone.
// The shipped-site test checks the closure marker when tooling changes.
export function spawnGame(spawn, lifetime, page = window) {
  const key = "addEventListener";
  const original = Object.getOwnPropertyDescriptor(page, key);
  const add = page[key];
  let sawShow = false;
  let installed = false;
  function register(type, listener, ...options) {
    const direct = !installed && (type === "pageshow" || type === "pagehide")
      && this === page && !options.length && typeof listener === "function"
      && Object.hasOwn(listener, "_wbg_cb_unref");
    if (sawShow && direct && type === "pagehide") {
      installed = true;
      return add.call(page, type, event => {
        if (event.persisted) listener.call(page, event);
      }, { signal: lifetime.signal });
    }
    sawShow = direct && type === "pageshow";
    return add.call(this, type, listener, ...options);
  }

  // Some browser configurations forbid shadowing a Window method.
  if (!Reflect.defineProperty(page, key, { value: register, configurable: true })) {
    return spawn();
  }
  try {
    spawn();
  } catch (error) {
    lifetime.abort();
    throw error;
  } finally {
    if (original) Object.defineProperty(page, key, original);
    else delete page[key];
  }
}
