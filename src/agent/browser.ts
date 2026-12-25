export interface BrowserFrame {
  url: string;
  image: string;
  width: number;
  height: number;
  canBack: boolean;
  canForward: boolean;
}

export interface OpenBrowser {
  id: string;
  devtools: boolean;
  frame: BrowserFrame;
}

export type BrowserAction =
  | { kind: "frame" | "capture" | "reload" | "back" | "forward" }
  | { kind: "navigate"; url: string }
  | { kind: "resize"; width: number; height: number }
  | {
      kind: "mouse";
      event: "mouseMoved" | "mousePressed" | "mouseReleased" | "mouseWheel";
      x: number;
      y: number;
      deltaX?: number;
      deltaY?: number;
      buttons?: number;
      clickCount?: number;
    }
  | {
      kind: "key";
      event: "keyDown" | "keyUp";
      key: string;
      code: string;
      modifiers: number;
      keyCode: number;
      text: string;
    }
  | { kind: "insert"; text: string };

export function pagePoint(
  rect: Pick<DOMRect, "left" | "top" | "width" | "height">,
  frame: Pick<BrowserFrame, "width" | "height">,
  clientX: number,
  clientY: number,
) {
  return {
    x: Math.max(0, Math.min(frame.width - 1, ((clientX - rect.left) * frame.width) / rect.width)),
    y: Math.max(0, Math.min(frame.height - 1, ((clientY - rect.top) * frame.height) / rect.height)),
  };
}

// A CDP round trip can take longer than one pointer event. Discard redundant
// frames and coalesce adjacent motion without reordering clicks or keystrokes.
export function queueAction(queue: BrowserAction[], action: BrowserAction) {
  const last = queue.at(-1);
  if (action.kind === "mouse" && last?.kind === "mouse" && last.event === action.event) {
    if (action.event === "mouseMoved") queue.pop();
    if (action.event === "mouseWheel") {
      queue.pop();
      action = {
        ...action,
        deltaX: (last.deltaX ?? 0) + (action.deltaX ?? 0),
        deltaY: (last.deltaY ?? 0) + (action.deltaY ?? 0),
      };
    }
  }
  if (last?.kind === "frame") queue.pop();
  queue.push(action);
}

// Compares addresses only. A page that failed to load keeps the address that was asked for, so
// the same origin does not mean that the app is on screen.
export function sameOrigin(page: string, url: string): boolean {
  try {
    return new URL(page).origin === new URL(url).origin;
  } catch {
    return false;
  }
}
