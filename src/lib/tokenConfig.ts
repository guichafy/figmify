import type {
  DesignSystemTokenConfig,
  DesignToken,
  TokenBaseline,
  TokenMappingEntry,
  TokenProposal,
  TokenProposalMapping,
} from "../types/index.ts";

export const TOKEN_PROPOSAL_FENCE = "figmify-token-proposal";

const ALLOWED_FORMATS = new Set([
  "tailwind-v4",
  "shadcn-css-vars",
  "css-vars",
  "dtcg-json",
  "custom",
]);

const ALLOWED_MODE_STRATEGIES = new Set([
  "class-dark",
  "data-theme",
  "media",
  "none",
]);

const ALLOWED_ACTIONS = new Set([
  "map_existing",
  "create_in_code",
  "update_value",
]);

const ALLOWED_TOKEN_TYPES = new Set([
  "color",
  "dimension",
  "typography",
  "string",
  "boolean",
]);

export function normalizeCssVarName(name: string): string {
  const cleaned = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return cleaned ? `--${cleaned}` : "--token";
}

export function isSafeRelativeRepoPath(raw: string): boolean {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 260) return false;
  if (trimmed.startsWith("/") || trimmed.startsWith("\\") || /^[a-zA-Z]:/.test(trimmed)) {
    return false;
  }
  const normalized = trimmed.replaceAll("\\", "/");
  return !normalized.split("/").some((segment) => segment === "" || segment === "." || segment === "..");
}

function asString(value: unknown, maxLen = 240): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  if (!trimmed) return null;
  return trimmed.slice(0, maxLen);
}

function asStringRecord(value: unknown): Record<string, string> {
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  const out: Record<string, string> = {};
  for (const [key, val] of Object.entries(value as Record<string, unknown>)) {
    const k = key.trim().slice(0, 80);
    const v = asString(val, 160);
    if (k && v) out[k] = v;
  }
  return out;
}

/**
 * Extract and strictly validate the latest closed ```figmify-token-proposal``` JSON block
 * emitted by Devin ACP (or the local simulator). Never throws on malformed assistant text.
 *
 * With a baseline, the agent only wrote what differs from it, and the rest comes from there.
 */
export function extractTokenProposal(text: string, baseline?: TokenBaseline | null): TokenProposal | null {
  const regex = /^`{3}figmify-token-proposal[^\n]*\n([\s\S]*?)^`{3}[ \t]*\r?$/gm;
  let lastRaw: string | null = null;
  for (const match of text.matchAll(regex)) {
    lastRaw = match[1].trim();
  }
  if (!lastRaw) return null;
  try {
    return parseTokenProposalJson(JSON.parse(lastRaw), baseline);
  } catch {
    return null;
  }
}

export function parseTokenProposalJson(raw: unknown, baseline?: TokenBaseline | null): TokenProposal | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const obj = raw as Record<string, unknown>;

  const rawFormat = asString(obj.format, 40) ?? baseline?.format ?? "css-vars";
  const format = ALLOWED_FORMATS.has(rawFormat) ? rawFormat : "custom";

  // Empty when the agent gave no valid answer. "none" would discard the saved strategy.
  const rawModeStrategy = asString(obj.modeStrategy, 40) ?? "";
  const modeStrategy = ALLOWED_MODE_STRATEGIES.has(rawModeStrategy) ? rawModeStrategy : "";

  const targetFiles = Array.isArray(obj.targetFiles)
    ? [...new Set(obj.targetFiles.map((f) => asString(f, 260)).filter((f): f is string => !!f && isSafeRelativeRepoPath(f)))]
    : baseline?.targetFiles ?? [];

  const cssPrefix = asString(obj.cssPrefix, 40);
  const notes = asString(obj.notes, 600);
  const summary = asString(obj.summary, 400);

  const rawMappings = Array.isArray(obj.mappings) ? obj.mappings : [];
  const mappings: TokenProposalMapping[] = [];
  const seen = new Set<string>();
  const known = new Map((baseline?.tokens ?? []).map((token) => [token.figmaTokenName.trim().toLowerCase(), token]));
  for (const item of rawMappings) {
    if (!item || typeof item !== "object" || Array.isArray(item)) continue;
    const entry = item as Record<string, unknown>;
    const figmaTokenName = asString(entry.figmaTokenName, 160);
    const codeToken = asString(entry.codeToken, 160);
    if (!figmaTokenName || !codeToken) continue;
    const dedup = figmaTokenName.toLowerCase();
    if (seen.has(dedup)) continue;
    seen.add(dedup);

    const shown = known.get(dedup);
    const modeValues = asStringRecord(entry.modeValues);
    const rawType = asString(entry.tokenType, 32) ?? shown?.tokenType ?? "color";
    const tokenType = ALLOWED_TOKEN_TYPES.has(rawType) ? rawType : "color";
    const rawAction = asString(entry.action, 32) ?? "map_existing";
    const action = (ALLOWED_ACTIONS.has(rawAction) ? rawAction : "map_existing") as TokenProposalMapping["action"];

    mappings.push({
      figmaTokenName,
      figmaCollection: asString(entry.figmaCollection, 120) ?? shown?.figmaCollection ?? null,
      tokenType,
      codeToken,
      // The class goes with the variable, so another variable does not inherit it.
      usageHint: asString(entry.usageHint, 120) ?? (shown?.codeToken === codeToken ? shown.usageHint : null),
      modeValues: Object.keys(modeValues).length ? modeValues : shown?.modeValues ?? {},
      action,
      reason: asString(entry.reason, 240),
      inferredFromLayers: entry.inferredFromLayers === true || shown?.inferredFromLayers === true,
    });
    if (mappings.length >= 256) break;
  }

  for (const name of Array.isArray(obj.rejected) ? obj.rejected : []) {
    if (typeof name === "string") seen.add(name.trim().toLowerCase());
  }
  for (const [name, token] of known) {
    if (!token.codeToken || seen.has(name) || mappings.length >= 256) continue;
    mappings.push({
      figmaTokenName: token.figmaTokenName,
      figmaCollection: token.figmaCollection,
      tokenType: token.tokenType,
      codeToken: token.codeToken,
      usageHint: token.usageHint,
      modeValues: token.modeValues,
      action: token.differs ? "update_value" : "map_existing",
      reason: token.differs ? "Vínculo do projeto com valor diferente do Figma" : "Encontrado no projeto pelo Figmify",
      inferredFromLayers: token.inferredFromLayers,
    });
  }

  const plannedCodeChanges = Array.isArray(obj.plannedCodeChanges)
    ? obj.plannedCodeChanges.map((item) => asString(item, 280)).filter((item): item is string => !!item).slice(0, 32)
    : [];

  const warnings = Array.isArray(obj.warnings)
    ? obj.warnings.map((item) => asString(item, 280)).filter((item): item is string => !!item).slice(0, 16)
    : [];

  if (!mappings.length && !targetFiles.length && !plannedCodeChanges.length) {
    return null;
  }

  return {
    summary,
    format,
    targetFiles,
    cssPrefix,
    modeStrategy,
    notes,
    mappings,
    plannedCodeChanges,
    warnings,
  };
}

export function mergeProposalIntoTokenConfig(
  current: DesignSystemTokenConfig | null | undefined,
  proposal: TokenProposal,
): DesignSystemTokenConfig {
  const base: DesignSystemTokenConfig = current ?? {
    format: "css-vars",
    targetFiles: [],
    cssPrefix: null,
    modeStrategy: "none",
    mappings: [],
    notes: null,
  };

  const mergedByKey = new Map<string, TokenMappingEntry>();
  for (const existing of base.mappings) {
    mergedByKey.set(existing.figmaTokenName.trim().toLowerCase(), existing);
  }

  for (const proposed of proposal.mappings) {
    const key = proposed.figmaTokenName.trim().toLowerCase();
    const prev = mergedByKey.get(key);
    mergedByKey.set(key, {
      id: prev?.id || `tok-${key.replace(/[^a-z0-9]+/g, "-")}`,
      figmaTokenName: proposed.figmaTokenName,
      figmaCollection: proposed.figmaCollection ?? prev?.figmaCollection ?? null,
      tokenType: proposed.tokenType,
      codeToken: proposed.codeToken,
      usageHint: proposed.usageHint ?? prev?.usageHint ?? null,
      modeValues:
        Object.keys(proposed.modeValues).length > 0
          ? proposed.modeValues
          : prev?.modeValues ?? {},
      source: proposed.inferredFromLayers ? "inferred_layer" : "agent_suggested",
      notes: proposed.reason ?? prev?.notes ?? null,
    });
  }

  return {
    format: proposal.format || base.format,
    targetFiles: proposal.targetFiles.length > 0 ? proposal.targetFiles : base.targetFiles,
    cssPrefix: proposal.cssPrefix ?? base.cssPrefix ?? null,
    modeStrategy: proposal.modeStrategy || base.modeStrategy,
    mappings: [...mergedByKey.values()],
    notes: proposal.notes ?? base.notes ?? null,
  };
}

export function defaultTokenExportPath(
  config: DesignSystemTokenConfig | null | undefined,
  format: "tailwind" | "shadcn" | "css" | "dtcg",
): string {
  const configured = config?.targetFiles.find((file) => {
    if (format === "dtcg") return file.endsWith(".json");
    return file.endsWith(".css") || file.endsWith(".scss");
  });
  if (configured) return configured;
  if (format === "shadcn") return "src/styles/theme.css";
  if (format === "tailwind") return "src/styles/theme.tokens.css";
  if (format === "css") return "src/styles/tokens.css";
  return "tokens/design-tokens.dtcg.json";
}

export type FigmaVariableValueType = "COLOR" | "FLOAT" | "STRING" | "BOOLEAN";

export function resolveVariableValueType(token: Pick<DesignToken, "rawValueType" | "tokenType">): FigmaVariableValueType {
  const raw = token.rawValueType?.trim().toUpperCase();
  if (raw === "COLOR" || raw === "FLOAT" || raw === "STRING" || raw === "BOOLEAN") {
    return raw;
  }
  switch (token.tokenType.toLowerCase()) {
    case "color":
      return "COLOR";
    case "dimension":
      return "FLOAT";
    case "boolean":
      return "BOOLEAN";
    default:
      return "STRING";
  }
}

export function isEditableFigmaVariable(token: DesignToken): boolean {
  return token.sourceKind === "figma_variable" && Boolean(token.sourceDocId);
}

export function normalizeHexForColorInput(value: string): string {
  const trimmed = value.trim();
  const short = /^#([0-9a-fA-F]{3})([0-9a-fA-F])?$/.exec(trimmed);
  if (short) {
    const [r, g, b] = short[1].split("");
    return `#${r}${r}${g}${g}${b}${b}`.toLowerCase();
  }
  const full = /^#([0-9a-fA-F]{6})([0-9a-fA-F]{2})?$/.exec(trimmed);
  if (full) {
    return `#${full[1]}`.toLowerCase();
  }
  return "#000000";
}

export type ParsedVariableValue =
  | { ok: true; value: string | number | boolean }
  | { ok: false; error: string };

export function parseVariableEditValue(
  valueType: FigmaVariableValueType,
  rawInput: string | boolean,
): ParsedVariableValue {
  if (valueType === "BOOLEAN") {
    if (typeof rawInput === "boolean") return { ok: true, value: rawInput };
    const lowered = rawInput.trim().toLowerCase();
    if (lowered === "true") return { ok: true, value: true };
    if (lowered === "false") return { ok: true, value: false };
    return { ok: false, error: "Escolha verdadeiro (true) ou falso (false)." };
  }

  const text = String(rawInput).trim();
  if (valueType === "COLOR") {
    const short = /^#([0-9a-fA-F]{3})([0-9a-fA-F])?$/.exec(text);
    if (short) {
      const [r, g, b] = short[1].split("");
      const a = short[2] ? `${short[2]}${short[2]}` : "";
      return { ok: true, value: `#${r}${r}${g}${g}${b}${b}${a}`.toUpperCase() };
    }
    if (/^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(text)) {
      return { ok: true, value: text.toUpperCase() };
    }
    return { ok: false, error: "Informe uma cor hexadecimal válida (ex.: #4F46E5)." };
  }

  if (valueType === "FLOAT") {
    const stripped = text.replace(/px$/i, "").trim().replace(",", ".");
    if (!stripped) {
      return { ok: false, error: "Informe um número válido (ex.: 8 ou 8px)." };
    }
    const parsed = Number(stripped);
    if (!Number.isFinite(parsed)) {
      return { ok: false, error: "Informe um número válido (ex.: 8 ou 8px)." };
    }
    return { ok: true, value: parsed };
  }

  return { ok: true, value: String(rawInput) };
}

/** The colors that shadcn/ui components read, with the class that uses each one and other names that designers give it. */
const SHADCN_COLORS: readonly [name: string, usage: string, otherNames: readonly string[]][] = [
  ["background", "bg-background", ["surface-default", "background-default", "background-primary", "bg-default", "page-background"]],
  ["foreground", "text-foreground", ["text-title", "text-default", "text-primary", "text-heading", "content-primary", "text-body"]],
  ["card", "bg-card", ["surface-card", "background-card", "card-background", "card-default"]],
  ["card-foreground", "text-card-foreground", []],
  ["popover", "bg-popover", ["surface-popover", "background-popover"]],
  ["popover-foreground", "text-popover-foreground", []],
  ["primary", "bg-primary", ["brand-color-primary", "brand-primary", "surface-primary", "primary-default", "action-primary"]],
  ["primary-foreground", "text-primary-foreground", ["text-on-primary", "on-primary", "text-invert", "text-inverse", "text-inverted"]],
  ["secondary", "bg-secondary", ["surface-secondary", "brand-color-secondary", "brand-secondary", "secondary-default"]],
  ["secondary-foreground", "text-secondary-foreground", ["text-on-secondary", "on-secondary"]],
  ["muted", "bg-muted", ["surface-subtle", "surface-muted", "background-subtle", "background-muted"]],
  ["muted-foreground", "text-muted-foreground", ["text-subtitle", "text-muted", "text-secondary", "text-subtle", "content-secondary"]],
  ["accent", "bg-accent", ["surface-accent", "surface-hover", "background-accent"]],
  ["accent-foreground", "text-accent-foreground", []],
  ["destructive", "bg-destructive", ["surface-danger", "surface-error", "brand-color-danger", "danger", "error", "danger-default", "error-default"]],
  ["border", "border-border", ["border-default", "border-primary", "stroke-default", "divider"]],
  ["input", "border-input", ["border-input", "input-border"]],
  ["ring", "ring-ring", ["border-focus", "focus-ring", "border-active"]],
];

/** `Colors/Surface/surface-default` is the same as `surface-default`. */
function meaningOf(name: string): string {
  const parts = name.split("/").map((part) => normalizeCssVarName(part).slice(2)).filter(Boolean);
  const kept = parts.filter((part, index) =>
    index === parts.length - 1 || !/^(colou?rs?|cor|cores|semantic|theme|tokens?|base|general|global)$/.test(part));
  return kept.filter((part, index) => !kept[index + 1]?.startsWith(`${part}-`)).join("-");
}

/**
 * Links from the colors of the design to the names of shadcn/ui, for a person to review. Leaves out
 * what is linked and what already has the name. Colors seen in the screens are preferred.
 */
export function suggestTokenMappings(
  tokens: readonly DesignToken[],
  mappings: readonly TokenMappingEntry[],
): TokenMappingEntry[] {
  const plain = (cssVar: string) => cssVar.trim().replace(/^--(color-)?/, "");
  const linkedTokens = new Set(mappings.map((entry) => entry.figmaTokenName.trim().toLowerCase()));
  const fromFigma = tokens.filter((token) => token.tokenType === "color" &&
    (token.sourceKind === "figma_variable" || token.sourceKind === "figma_style"));
  const taken = new Set([...mappings.map((entry) => plain(entry.codeToken)), ...fromFigma.map((token) => plain(token.cssVar))]);

  const byMeaning = new Map<string, DesignToken>();
  for (const token of fromFigma) {
    if (token.mappedCodeToken || linkedTokens.has(token.name.trim().toLowerCase())) continue;
    const meaning = meaningOf(token.name);
    const found = byMeaning.get(meaning);
    if (!found || (token.inUse && !found.inUse)) byMeaning.set(meaning, token);
  }

  const suggested: TokenMappingEntry[] = [];
  const used = new Set<DesignToken>();
  for (const [name, usageHint, otherNames] of SHADCN_COLORS) {
    if (taken.has(name)) continue;
    const candidates = [name, ...otherNames]
      .map((meaning) => byMeaning.get(meaning))
      .filter((token): token is DesignToken => token !== undefined && !used.has(token));
    const token = candidates.find((item) => item.inUse) ?? candidates[0];
    if (!token) continue;
    used.add(token);
    suggested.push({
      id: `suggested-${name}`,
      figmaTokenName: token.name,
      figmaCollection: token.collection || null,
      tokenType: "color",
      codeToken: `--${name}`,
      usageHint,
      modeValues: token.modeValues ?? {},
      source: "auto_discovered",
      notes: null,
    });
  }
  return suggested;
}
