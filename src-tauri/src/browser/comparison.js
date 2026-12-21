// Runs in the preview's isolated CDP world. No design data or page scripts here.
(async () => {
  const scrolls = [];
  const effects = [];
  const finalFrames = [];
  const roots = [document];
  // Overlay scrollbars keep fading long after the scroll offset returns to 0.
  const bars = new CSSStyleSheet();
  bars.replaceSync("* {scrollbar-width: none !important}");
  const instant = (node, left, top) => node.scrollTo({ left, top, behavior: "instant" });
  const paint = () => new Promise(resolve => requestAnimationFrame(resolve));

  // A dropped RPC, a suspended renderer or a page entering the back/forward
  // cache must not leave the shared page in its comparison state.
  function restore() {
    if (globalThis.restoreComparison !== restore) return false;
    delete globalThis.restoreComparison;
    clearTimeout(timer);
    removeEventListener("pagehide", restore);
    const atOrigin = scrolls.every(([node]) =>
      node === window ? !scrollX && !scrollY : !node.scrollLeft && !node.scrollTop);
    for (const frame of finalFrames) frame.cancel();
    for (const [effect, target] of effects) effect.target = target;
    for (const root of roots) {
      const index = root.adoptedStyleSheets.indexOf(bars);
      if (index !== -1) root.adoptedStyleSheets.splice(index, 1);
    }
    for (const [node, x, y] of scrolls) instant(node, x, y);
    return atOrigin;
  }
  const timer = setTimeout(restore, 8000);
  globalThis.restoreComparison = restore;
  addEventListener("pagehide", restore, { once: true });
  try {
    scrolls.push([window, scrollX, scrollY]);
    for (const root of roots) {
      for (const el of root.querySelectorAll("*")) {
        if (el.shadowRoot) roots.push(el.shadowRoot);
        if (el !== document.scrollingElement && (el.scrollLeft || el.scrollTop)) {
          scrolls.push([el, el.scrollLeft, el.scrollTop]);
        }
      }
    }
    for (const root of roots) root.adoptedStyleSheets.push(bars);
    for (const [node, x, y] of scrolls) {
      if (x || y) instant(node, 0, 0);
    }
    await paint();
    if (globalThis.restoreComparison !== restore) return false;

    // Detach the visual effect, leaving the animation's own clock, playback
    // rate, listeners and paused/running state alone. Loops and transitions
    // expose the underlying CSS. A finite entrance with forwards fill needs
    // its end pose, even if its underlying style is hidden.
    for (const animation of document.getAnimations()) {
      const effect = animation.effect;
      if (!effect?.target) continue;
      const { endTime, fill } = effect.getComputedTiming();
      if (Number.isFinite(endTime) && (fill === "forwards" || fill === "both")) {
        const frame = new Animation(new KeyframeEffect(effect));
        finalFrames.push(frame);
        frame.currentTime = endTime;
      }
      effects.push([effect, effect.target]);
      effect.target = null;
    }
    await document.fonts.ready;
    await paint();
    await paint();
    return globalThis.restoreComparison === restore;
  } catch (error) {
    restore();
    throw error;
  }
})()
