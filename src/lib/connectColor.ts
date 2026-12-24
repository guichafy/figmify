import type { DesignToken, FigNode, RepoTokenEntry } from "../types/index.ts";
import { paintToHex } from "./figmaGeometry.ts";

export function solidBackground(node?: FigNode) {
  const paints = node?.fills.filter((fill) => fill.visible && fill.opacity > 0) ?? [];
  const fill = paints[0];
  if (paints.length !== 1 || node?.opacity !== 1 || fill.paintType !== "SOLID" ||
    fill.opacity !== 1 || fill.color?.a !== 1) return null;
  return { hex: paintToHex(fill)!, variable: fill.boundVariable || node.boundVariables?.fills };
}

export function matchingColorToken(tokens: DesignToken[], hex: string, variable?: string | null) {
  const matches = tokens.filter((token) => {
    if (token.tokenType !== "color") return false;
    if (variable) return [token.id, token.name, token.cssVar].includes(variable);
    return [token.value, ...Object.values(token.modeValues ?? {})].some((value) =>
      value.toUpperCase() === hex);
  });
  return matches.length === 1 ? matches[0] : null;
}

// CSS aliases are only comparable when every link resolves unambiguously in the chosen mode.
export function resolveRepoColor(entry: RepoTokenEntry, colors: RepoTokenEntry[]) {
  const seen = new Set<string>();
  let current = entry;
  while (!seen.has(current.name)) {
    seen.add(current.name);
    const value = current.value.trim();
    const alias = /^var\(\s*(--[\w-]+)\s*\)$/.exec(value);
    if (!alias) return value;
    const matches = colors.filter((item) => item.name === alias[1] && item.mode === entry.mode);
    if (matches.length !== 1) return null;
    current = matches[0];
  }
  return null;
}
