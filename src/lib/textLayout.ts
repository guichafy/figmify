import type { StyledTextSegment, TextStyle } from "../types";
import { textRunsByLine } from "./figmaGeometry.ts";

export interface TextRun {
  text: string;
  rtl?: boolean;
  style?: StyledTextSegment;
  width: number;
}

export interface TextLine {
  native?: boolean;
  runs: TextRun[];
  /** Without the spaces at the end, which hang outside the box as in CSS. */
  width: number;
}

/** Width of a text in a CSS font. */
export type MeasureText = (text: string, font: string) => number;

export interface TextBox {
  text: TextStyle;
  width: number;
}

interface Resolution {
  family: string;
  resolved: string;
  bundled: boolean;
  missing: boolean;
}

export interface Typography {
  families: Resolution[];
  layouts: {
    width: number;
    runs: {
      start: number;
      end: number;
      width: number;
      rtl: boolean;
      ellipsis: boolean;
      style: number | null;
      fallback?: string;
    }[];
  }[][];
}

const resolutions = new Map<string, Resolution>();
const glyphFallbacks = new WeakMap<TextStyle, Map<string, Set<string>>>();
export const alternateFonts = (text: TextStyle, family: string) => glyphFallbacks.get(text)?.get(family);
const measured = new WeakMap<TextStyle, { width: number; lines: TextLine[] }>();
let revision = 0;
const listeners = new Set<() => void>();
export const typographyRevision = () => revision;
export function listenToTypography(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

export const resolvedFont = (family: string) => resolutions.get(family);
export function nativeLayout(text: TextStyle, width: number) {
  const stored = measured.get(text);
  return stored?.width === width ? stored.lines : undefined;
}

/** The window retains metrics with the immutable text received in a patch.
 * Old answers cannot replace a new text with the same layer ID. */
export function registerTypography(boxes: TextBox[], response: Typography) {
  for (const font of response.families) resolutions.set(font.family, font);
  response.layouts.forEach((layout, index) => {
    const { text, width } = boxes[index];
    const chars = Array.from(text.characters);
    const extra = new Map<string, Set<string>>();
    const lines: TextLine[] = layout.map((line) => ({
      native: true, width: line.width,
      runs: line.runs.map((part) => {
        const style = part.style == null ? undefined : text.styledSegments?.[part.style];
        if (part.fallback) {
          const family = style?.fontFamily ?? text.fontFamily;
          if (!extra.has(family)) extra.set(family, new Set());
          extra.get(family)!.add(part.fallback);
        }
        const fallback: StyledTextSegment | undefined = part.fallback ? {
          start: part.start, end: part.end, fontWeight: null, fontSize: null, color: null,
          ...style, fontFamily: part.fallback,
        } : undefined;
        return {
          text: part.ellipsis ? "…" : chars.slice(part.start, part.end).join(""),
          width: part.width, rtl: part.rtl, style: fallback ?? style,
        };
      }),
    }));
    if (extra.size) glyphFallbacks.set(text, extra);
    else glyphFallbacks.delete(text);
    measured.set(text, { width, lines });
  });
  forgetTextLayouts();
  revision++;
  listeners.forEach((notify) => notify());
}

/** Bundled Inter is addressed separately so a different installed version never wins by accident. */
export function fontStack(family: string) {
  const match = resolutions.get(family);
  const name = (match?.resolved ?? family).replace(/["\\\r\n]/g, "");
  return (match?.bundled ? '"Figmify Inter", ' : "") + `"${name}", system-ui, sans-serif`;
}

export const italicText = (text: TextStyle, style?: StyledTextSegment) =>
  style?.italic ?? /italic|oblique/i.test(text.fontStyle);

export const cssFont = (text: TextStyle, style?: StyledTextSegment) =>
  `${italicText(text, style) ? "italic " : ""}${style?.fontWeight ?? text.fontWeight} ${style?.fontSize ?? text.fontSize}px ${fontStack(style?.fontFamily ?? text.fontFamily)}`;

const IDEOGRAPH = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u;
const LETTER = /\p{L}/u;
const CLOSING = /[\p{Pe}\p{Pf}\p{Po}ー]/u;
const JOINED = /[\p{M}\u200d\ufe0f]/u;
const isSpace = (char: string) => char === " " || char === "\t";

/** Where the browser also breaks a line: after spaces and hyphens, and between ideographs. */
function canBreak(before: string, after: string, previous = "") {
  if (isSpace(before)) return !isSpace(after);
  if (isSpace(after)) return false;
  // Before a number, a hyphen that follows no word is a minus sign.
  if (before === "-") return LETTER.test(after) || (/\d/.test(after) && /[\p{L}\d]/u.test(previous));
  if (before === "—" || before === "–") return !CLOSING.test(after);
  return (IDEOGRAPH.test(before) || IDEOGRAPH.test(after)) && !CLOSING.test(after);
}

/** CSS keeps lengths in steps of 1/64 px, so a text that fills its box exactly may measure a bit more. */
const TOLERANCE = 1 / 64;

/** Lines of a text in a box of `width`, with the typed breaks and the ones that the box needs. */
export function layoutText(text: TextStyle, width: number, measure: MeasureText): TextLine[] {
  const native = nativeLayout(text, width);
  if (native) return native;
  const spacing = text.letterSpacing ?? 0;
  type Char = { char: string; style?: StyledTextSegment };
  const lineOf = (chars: Char[]): TextLine => {
    const runs: TextRun[] = [];
    for (const { char, style } of chars) {
      const last = runs.at(-1);
      if (last && last.style === style) last.text += char;
      else runs.push({ text: char, style, width: 0 });
    }
    let total = 0;
    for (const run of runs) {
      run.width = measure(run.text, cssFont(text, run.style)) + spacing * Array.from(run.text).length;
      total += run.width;
    }
    for (const run of [...runs].reverse()) {
      const hanging = /[ \t]*$/.exec(run.text)![0];
      if (hanging) total -= measure(hanging, cssFont(text, run.style)) + spacing * hanging.length;
      if (hanging.length < run.text.length) break;
    }
    return { runs, width: total };
  };
  return textRunsByLine(text).flatMap((typed) => {
    const chars = typed.flatMap(({ text: part, style }) => Array.from(part, (char): Char => ({ char, style })));
    const whole = lineOf(chars);
    if (text.autoWidth || whole.width <= width + TOLERANCE) return [whole];
    const lines: TextLine[] = [];
    let start = 0;
    let fitting = 0;
    const cut = (end: number) => {
      lines.push(lineOf(chars.slice(start, end)));
      start = fitting = end;
    };
    const fits = (end: number) => lineOf(chars.slice(start, end)).width <= width + TOLERANCE;
    for (let end = 1; end <= chars.length; end++) {
      if (end < chars.length && !canBreak(chars[end - 1].char, chars[end].char, chars[end - 2]?.char)) continue;
      if (!fits(end) && fitting > start) cut(fitting);
      // A word longer than the box breaks anywhere.
      while (!fits(end)) {
        let at = start + 1;
        for (let next = at + 1; next < end; next++) {
          if (JOINED.test(chars[next].char) || chars[next - 1].char === "\u200d") continue;
          if (!fits(next)) break;
          at = next;
        }
        if (at >= end) break;
        cut(at);
      }
      fitting = end;
    }
    if (start < chars.length) cut(chars.length);
    return lines;
  });
}

let saved = new WeakMap<TextStyle, { width: number; lines: TextLine[] }>();

/** The same as `layoutText`, kept while the text and the box do not change. The canvas draws many times each second. */
export function savedTextLayout(text: TextStyle, width: number, measure: MeasureText): TextLine[] {
  const before = saved.get(text);
  if (before?.width === width) return before.lines;
  const lines = layoutText(text, width, measure);
  saved.set(text, { width, lines });
  return lines;
}

/** A font that finished loading changes the width of the words. */
export function forgetTextLayouts() {
  saved = new WeakMap();
}

let context: CanvasRenderingContext2D | null | undefined;

/** Measures with the browser. Without one, the widths are unknown and only the typed breaks remain. */
export const measureInBrowser: MeasureText = (text, font) => {
  if (context === undefined) context = typeof document === "undefined" ? null : document.createElement("canvas").getContext("2d");
  if (!context) return 0;
  context.font = font;
  return context.measureText(text).width;
};
