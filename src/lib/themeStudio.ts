export type Oklch = { l: number; c: number; h: number; a: number };
export type Swatches = Partial<Record<"light" | "dark", Record<string, Oklch>>>;

function channels(hex: string) {
  const bytes = hex.slice(1).match(/../g)?.map((byte) => parseInt(byte, 16) / 255) ?? [];
  return [bytes[0], bytes[1], bytes[2], bytes[3] ?? 1];
}

const linear = (v: number) => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;

export function toOklch(hex: string): Oklch {
  const [r, g, b] = channels(hex).map(linear);
  const l = Math.cbrt(.4122214708 * r + .5363325363 * g + .0514459929 * b);
  const m = Math.cbrt(.2119034982 * r + .6806995451 * g + .1073969566 * b);
  const s = Math.cbrt(.0883024619 * r + .2817188376 * g + .6299787005 * b);
  const x = 1.9779984951 * l - 2.428592205 * m + .4505937099 * s;
  const y = .0259040371 * l + .7827717662 * m - .808675766 * s;
  const c = Math.hypot(x, y);
  return {
    l: Number((.2104542553 * l + .793617785 * m - .0040720468 * s).toFixed(4)),
    c: Number(c.toFixed(4)),
    h: c < .00001 ? 0 : Number(((Math.atan2(y, x) * 180 / Math.PI + 360) % 360).toFixed(2)),
    a: Number(channels(hex)[3].toFixed(4)),
  };
}

export type ThemeLiterals = Partial<Record<"light" | "dark", Record<string, string>>>;

export function swatchCss(swatches: Swatches = {}, literals: ThemeLiterals = {}, fixes: ThemeLiterals = {}) {
  return (["light", "dark"] as const).map((mode) => {
    const values = { ...literals[mode] };
    for (const [key, { l, c, h, a }] of Object.entries(swatches[mode] ?? {})) {
      values[key] = `oklch(${l} ${c} ${h} / ${a})`;
    }
    Object.assign(values, fixes[mode]);
    const lines = Object.entries(values).map(([key, value]) => `${key}: ${value};`);
    return lines.length ? `${mode === "light" ? ":root" : ".dark"} { ${lines.join(" ")} }` : "";
  }).join("\n").trim();
}

export function formatContrast(ratio: number) {
  return ratio.toFixed(2).replace(".", ",") + "∶1";
}
