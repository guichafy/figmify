import { useEffect, useRef, type KeyboardEvent, type MouseEvent, type PointerEvent } from "react";
import { dragFrom, fire, fireAt, releaseHeld, timersOf, type Playback } from "../lib/prototype";
import type { ParsedFigDocument } from "../types";

/** A smaller movement while pressing is still a click. */
const DRAG_DISTANCE = 8;

/** Layer IDs from the screen to the one under the pointer. */
function liveControl(target: EventTarget | null) {
  return target instanceof Element && !!target.closest("[data-live-control]");
}

function pathOf(target: EventTarget | null): string[] {
  const ids: string[] = [];
  let layer = target instanceof Element ? target.closest("[data-fig-layer]") : null;
  while (layer) {
    ids.unshift(layer.getAttribute("data-fig-layer")!);
    layer = layer.parentElement?.closest("[data-fig-layer]") ?? null;
  }
  return ids;
}

interface Press {
  path: string[];
  x: number;
  y: number;
  dragged: boolean;
  /** The press itself did something, so releasing outside a click is not a miss. */
  acted: boolean;
}

/**
 * Turns the pointer, the keyboard and the clock into prototype triggers. `apply` runs a change over
 * the latest playback and tells whether it did something. Clicks come from the pointer events because
 * a variant shown while pressing removes the pressed element, and the browser would not send the click.
 */
export function usePrototypeInput(doc: ParsedFigDocument, state: Playback, apply: (change: (old: Playback) => Playback) => boolean, onMiss: () => void) {
  const hovered = useRef<string[]>([]);
  const pointer = useRef({ x: NaN, y: NaN });
  const press = useRef<Press | null>(null);
  const timers = useRef(new Map<string, ReturnType<typeof setTimeout>>());

  useEffect(() => {
    const due = timersOf(state, doc);
    for (const [key, timer] of timers.current) {
      if (due.some((item) => item.key === key)) continue;
      clearTimeout(timer);
      timers.current.delete(key);
    }
    for (const { key, layerId, delay } of due) {
      if (timers.current.has(key)) continue;
      timers.current.set(key, setTimeout(() => apply((old) => fireAt(old, doc, layerId, "AFTER_TIMEOUT")), delay));
    }
  }, [state, doc]);
  useEffect(() => () => {
    timers.current.forEach(clearTimeout);
    timers.current.clear();
  }, []);

  const hover = (path: string[]) => {
    const [before, now] = [hovered.current, path];
    hovered.current = path;
    apply((old) => {
      let next = releaseHeld(old, doc, "ON_HOVER", now);
      for (const id of before.filter((item) => !now.includes(item)).reverse()) next = fireAt(next, doc, id, "MOUSE_LEAVE");
      for (const id of now.filter((item) => !before.includes(item))) {
        next = fireAt(fireAt(next, doc, id, "MOUSE_ENTER"), doc, id, "ON_HOVER");
      }
      return next;
    });
  };

  const release = (path: string[], cancelled: boolean) => {
    const pressed = press.current;
    press.current = null;
    if (!pressed) return;
    const acted = apply((old) => {
      let next = cancelled ? old : fire(old, doc, path, "MOUSE_UP");
      const held = next.held.find((item) => item.link.trigger === "ON_PRESS");
      next = releaseHeld(next, doc, "ON_PRESS");
      if (cancelled || pressed.dragged) return next;
      // As in the browser, a click belongs to the layers that got both the press and the release.
      const clicked = held && path.includes(held.hostId) ? pressed.path : pressed.path.filter((id, index) => path[index] === id);
      return fire(next, doc, clicked, "ON_CLICK");
    });
    if (!acted && !pressed.acted && !pressed.dragged && !cancelled && path.length) onMiss();
  };
  const latestRelease = useRef(release);
  latestRelease.current = release;

  useEffect(() => {
    // The button may be released outside the prototype.
    const up = (event: globalThis.PointerEvent) =>
      latestRelease.current(pathOf(event.target), event.type === "pointercancel");
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
    return () => {
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
    };
  }, []);

  return {
    onPointerMove(event: PointerEvent) {
      const { clientX: x, clientY: y } = event;
      // The browser repeats the event when the layers change under a still pointer. Reacting to it
      // would alternate variants of different sizes forever.
      if (x === pointer.current.x && y === pointer.current.y) return;
      pointer.current = { x, y };
      if (event.pointerType !== "touch") hover(pathOf(event.target));
      const pressed = press.current;
      if (!pressed || pressed.dragged) return;
      const gesture = { x: x - pressed.x, y: y - pressed.y };
      if (Math.hypot(gesture.x, gesture.y) >= DRAG_DISTANCE) {
        pressed.dragged = apply((old) => dragFrom(old, doc, pressed.path, gesture));
      }
    },
    onPointerLeave() {
      pointer.current = { x: NaN, y: NaN };
      hover([]);
    },
    onPointerDown(event: PointerEvent) {
      if (event.button !== 0 || liveControl(event.target)) return;
      const path = pathOf(event.target);
      const acted = apply((old) => fire(fire(old, doc, path, "MOUSE_DOWN"), doc, path, "ON_PRESS"));
      press.current = { path, x: event.clientX, y: event.clientY, dragged: false, acted };
    },
    onClick(event: MouseEvent) {
      // Native controls own the pointer and keyboard. Labels also dispatch a forwarded input click.
      if (liveControl(event.target) && event.target instanceof Element && !event.target.closest("button, input, textarea, select")) return;
      if (event.detail === 0 || liveControl(event.target)) apply((old) => fire(old, doc, pathOf(event.target), "ON_CLICK"));
    },
    onKeyDown(event: KeyboardEvent) {
      if (liveControl(event.target)) return;
      if (event.key !== "Enter" && event.key !== " ") return;
      if (apply((old) => fire(old, doc, pathOf(event.target), "ON_CLICK"))) event.preventDefault();
    },
  };
}
