(function freezePicker(enabled) {
  const key = Symbol.for("figmify.inspection.restore");
  window[key]?.();
  if (!enabled) return;
  const paused = [];
  const visited = new Set();
  function pause(root) {
    if (visited.has(root) || visited.size >= 256) return;
    visited.add(root);
    for (const effect of root.getAnimations()) {
      if (effect.playState === "running") {
        paused.push(effect);
        effect.pause();
      }
    }
    for (const child of root.querySelectorAll("*")) {
      if (child.shadowRoot) pause(child.shadowRoot);
      if (child.localName === "iframe" && child.contentDocument) pause(child.contentDocument);
    }
  }
  function restore() {
    clearTimeout(timer);
    removeEventListener("pagehide", restore);
    delete window[key];
    for (const effect of paused) {
      try { if (effect.playState === "paused") effect.play(); } catch { /* detached */ }
    }
  }
  // The WebView can disappear before its cleanup IPC reaches the browser.
  const timer = setTimeout(restore, 60000);
  window[key] = restore;
  addEventListener("pagehide", restore, { once: true });
  try { pause(document); }
  catch (error) { restore(); throw error; }
})
