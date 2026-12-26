// Pure classification, preview-mode, and React DevTools-style viewport helpers
// for the component catalog view.
// Tested directly with `node --experimental-strip-types` (no JSX, no enum).

import type { ComponentColors, StyleEvidence } from "./connectColor.ts";
import type { ResolvedContext } from "./previewContext.ts";
import type {
  ComponentStylePlan,
  DesignSystemProfile,
  MetricValues,
  PropMapping,
  ScannedComponent,
  WorkbenchPreviewSnapshot,
} from "../types/index.ts";

export type WorkbenchComponentGroup = "design-system" | "project";
export type WorkbenchViewportPreset = "desktop" | "tablet" | "mobile";
export type WorkbenchInspectViewMode = "context" | "focus";
export type WorkbenchPreviewKind = "live" | "simulated" | "unavailable";

const APPEARANCE_PROPS = ["variant", "size", "tone", "color", "disabled", "severity",
  "checked", "orientation", "density", "active", "required"];

export function appearanceProps(props: Record<string, string>) {
  // `value` is text on a card and a measure on a progress bar. Only the number changes the look.
  return Object.fromEntries(Object.entries(props).filter(([name, value]) => value !== "" &&
    (APPEARANCE_PROPS.includes(name) || name === "value" && Number.isFinite(Number(value)))));
}

// What a prop means when the code leaves it out, as the link declares it. A measured `value` has
// no such look: the link only offers a sample number.
export function unwrittenDefaults(mappings: PropMapping[]) {
  return Object.fromEntries(mappings.flatMap(({ codeProp, defaultValue }) =>
    codeProp !== "value" && defaultValue != null ? [[codeProp, defaultValue]] : []));
}

type RenderProps = Record<string, string | number | boolean>;

// The isolated renderer receives data only. Leave optional defaults to React and
// decline mappings that would need executable code, JSX or structured values.
export function isolatedProps(values: Record<string, string>, mappings: PropMapping[], specs: ScannedComponent["props"]): RenderProps | null {
  const props: RenderProps = {};
  for (const [key, value] of Object.entries(values)) {
    if (!/^[a-zA-Z_][\w-]*$/.test(key) || /^on[A-Z]/.test(key) ||
        ["__proto__", "prototype", "constructor", "ref", "key", "dangerouslySetInnerHTML", "style"].includes(key)) return null;
    const spec = specs.find((item) => item.name === key);
    const mapped = mappings.find((item) => item.codeProp === key)?.propType;
    const kind = (spec?.propType || mapped || "string").replace(/\s*\|\s*(undefined|null)\b/g, "").trim();
    if (spec?.options?.length && !spec.options.includes(value)) return null;
    if (kind === "boolean" || mapped === "boolean") {
      if (!/^(true|false)$/i.test(value)) return null;
      props[key] = value.toLowerCase() === "true";
    } else if (kind === "number" || mapped === "number") {
      if (!value.trim() || !Number.isFinite(Number(value))) return null;
      props[key] = Number(value);
    } else {
      if (/=>|\[\]|\{|\b(object|function|ReactElement|Element)\b/i.test(kind) || value === "[object Object]") return null;
      props[key] = value;
    }
  }
  // Scanner defaults may be the first enum option, not a real React default.
  if (specs.some((item) => item.required && !Object.hasOwn(props, item.name))) return null;
  return props;
}

export interface IsolatedExample {
  props: RenderProps;
  content: Record<string, unknown>;
  width?: number;
  height?: number;
  context: ResolvedContext | null;
}

export type LinkedReading = Pick<InspectorStateSnapshot, "colors" | "metrics" | "evidence"> & {
  issue?: string;
  isolated?: boolean;
  inherited?: string[];
  insets?: Record<string, number>;
};
export type MeasureLinks = (
  queries: { componentId: string; comparison: Record<string, string>; unwritten: Record<string, string>; props: RenderProps | null }[],
  plans: Record<string, ComponentStylePlan>,
  context: ResolvedContext,
  signal: AbortSignal,
  onProgress: (done: number) => void,
) => Promise<LinkedReading[]>;

export interface InspectorRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface InspectorRuntimeProp {
  name: string;
  value: string;
}

export interface InspectorStateSnapshot {
  componentId: string;
  instanceIndex: number;
  instanceCount: number;
  rect: InspectorRect | null;
  viewportWidth: number;
  viewportHeight: number;
  runtimeProps: InspectorRuntimeProp[];
  colors: ComponentColors | null;
  metrics: MetricValues | null;
  evidence: StyleEvidence | null;
  propsMatch: boolean;
  /** The component was mounted on its own, because no instance of the app looks like the variant. */
  isolated?: boolean;
  issue?: string;
  mountedCounts: Record<string, number>;
  currentPath: string;
}

const BROAD_SCOPES = new Set(["", ".", "./", "/", "@", "@/", "src", "./src", "/src"]);
const APP_ROOT_NAMES = new Set(["app", "main", "root", "router", "routes"]);

export const VIEWPORT_WIDTH_BY_PRESET: Record<WorkbenchViewportPreset, number> = {
  desktop: 1440,
  tablet: 768,
  mobile: 390,
};

export function isRepoScannedComponent(comp: Pick<ScannedComponent, "id">): boolean {
  return comp.id.startsWith("repo-");
}

/**
 * Matches the 7 built-in generic primitives rendered by `DesignSystemPreview`.
 * Kept as a single source of truth so UI badges stay honest about simulated vs. real previews.
 */
export function hasSimulatedPreview(componentName: string): boolean {
  const lower = componentName.trim().toLowerCase();
  if (!lower) return false;
  return (
    lower.includes("segmented") ||
    lower.includes("button") ||
    lower === "btn" ||
    lower.includes("badge") ||
    lower.includes("pill") ||
    lower.includes("tag") ||
    lower.includes("chip") ||
    lower.includes("metric") ||
    lower.includes("card") ||
    lower.includes("kpi") ||
    lower.includes("field") ||
    lower.includes("input") ||
    lower.includes("quickaction") ||
    lower.includes("tile") ||
    lower.includes("alert") ||
    lower.includes("banner")
  );
}

function normalizePath(value: string): string {
  return value.trim().replace(/\\/g, "/").replace(/\/+$/, "");
}

function isAppShellFile(comp: Pick<ScannedComponent, "name" | "filePath">): boolean {
  const lowerName = comp.name.trim().toLowerCase();
  const rel = normalizePath(comp.filePath).toLowerCase();
  if (APP_ROOT_NAMES.has(lowerName)) {
    return true;
  }
  return (
    rel === "src/app.tsx" ||
    rel === "src/main.tsx" ||
    rel === "app.tsx" ||
    rel.startsWith("src/pages/") ||
    rel.startsWith("pages/") ||
    rel.startsWith("src/app/") ||
    rel.startsWith("app/")
  );
}

function matchesPackageScope(
  comp: Pick<ScannedComponent, "importPath" | "filePath">,
  rawScope: string,
): boolean {
  const scope = normalizePath(rawScope);
  if (BROAD_SCOPES.has(scope)) return false;

  const importPath = normalizePath(comp.importPath);
  if (importPath === scope || importPath.startsWith(`${scope}/`)) {
    return true;
  }

  const filePath = normalizePath(comp.filePath);
  if (scope.startsWith("@/")) {
    const srcRelative = `src/${scope.slice(2)}`;
    if (
      filePath === `${srcRelative}.tsx` ||
      filePath === `${srcRelative}.ts` ||
      filePath.startsWith(`${srcRelative}/`)
    ) {
      return true;
    }
  } else if (scope.startsWith("./")) {
    const stripped = scope.slice(2);
    if (
      filePath === `${stripped}.tsx` ||
      filePath === `${stripped}.ts` ||
      filePath.startsWith(`${stripped}/`)
    ) {
      return true;
    }
  }
  return false;
}

export function classifyWorkbenchComponent(
  comp: ScannedComponent,
  activeDesignSystem: DesignSystemProfile | null,
): WorkbenchComponentGroup {
  if (!isRepoScannedComponent(comp)) {
    return "design-system";
  }

  const inProfileCatalog = activeDesignSystem?.catalogComponents.some(
    (item) =>
      item.name === comp.name &&
      normalizePath(item.importPath) === normalizePath(comp.importPath) &&
      item.exportType === comp.exportType,
  );
  if (inProfileCatalog) {
    return "design-system";
  }

  if (isAppShellFile(comp)) {
    return "project";
  }

  if (activeDesignSystem?.packageScope && matchesPackageScope(comp, activeDesignSystem.packageScope)) {
    return "design-system";
  }

  return "project";
}

export function groupWorkbenchComponents(
  components: ScannedComponent[],
  activeDesignSystem: DesignSystemProfile | null,
): { designSystem: ScannedComponent[]; project: ScannedComponent[] } {
  const designSystem: ScannedComponent[] = [];
  const project: ScannedComponent[] = [];
  for (const comp of components) {
    if (classifyWorkbenchComponent(comp, activeDesignSystem) === "design-system") {
      designSystem.push(comp);
    } else {
      project.push(comp);
    }
  }
  return { designSystem, project };
}

export function resolveWorkbenchPreviewKind(params: {
  componentName: string;
  componentGroup: WorkbenchComponentGroup;
  isRepoComponent: boolean;
  livePreviewReady: boolean;
  preferLiveForDesignSystem?: boolean;
}): WorkbenchPreviewKind {
  const simulated = hasSimulatedPreview(params.componentName);
  if (params.isRepoComponent && params.livePreviewReady) {
    if (params.componentGroup === "project") {
      return "live";
    }
    if (params.preferLiveForDesignSystem || !simulated) {
      return "live";
    }
  }
  if (simulated) {
    return "simulated";
  }
  return "unavailable";
}

export function isLivePreviewRunning(
  snapshot: WorkbenchPreviewSnapshot | null,
): snapshot is WorkbenchPreviewSnapshot & { baseUrl: string; token: string } {
  return Boolean(
    snapshot &&
      snapshot.status === "running" &&
      snapshot.baseUrl &&
      snapshot.token,
  );
}

export function buildWorkbenchAppUrl(baseUrl: string, token: string): string {
  const cleanBase = baseUrl.replace(/\/+$/, "");
  const url = new URL(`${cleanBase}/`);
  url.searchParams.set("__figmify_token", token);
  return url.toString();
}

/**
 * Computes the external CSS transform for the true-width real-app iframe.
 * Keeping `iframeHeight` independent of `viewMode` prevents reflow when toggling
 * between full-page context ("Na página") and zoomed spotlight ("Focar").
 */
export function computeInspectorTransform(params: {
  stageWidth: number;
  stageHeight: number;
  viewportWidth: number;
  viewMode: WorkbenchInspectViewMode;
  rect: InspectorRect | null;
}): {
  iframeWidth: number;
  iframeHeight: number;
  scale: number;
  translateX: number;
  translateY: number;
} {
  const stageWidth = Math.max(240, params.stageWidth);
  const stageHeight = Math.max(240, params.stageHeight);
  const viewportWidth = Math.max(320, params.viewportWidth);

  const fitScale = Math.min(1, stageWidth / viewportWidth);
  const iframeHeight = Math.max(640, Math.ceil(stageHeight / fitScale));

  if (
    params.viewMode === "focus" &&
    params.rect &&
    params.rect.width > 0 &&
    params.rect.height > 0
  ) {
    const pad = Math.min(
      40,
      Math.max(16, Math.round(Math.min(params.rect.width, params.rect.height) * 0.15)),
    );
    const focusW = params.rect.width + pad * 2;
    const focusH = params.rect.height + pad * 2;
    const scale = Math.min(1.5, Math.max(0.2, Math.min(stageWidth / focusW, stageHeight / focusH)));
    const centerX = params.rect.left + params.rect.width / 2;
    const centerY = params.rect.top + params.rect.height / 2;
    const translateX = Math.round(stageWidth / 2 - centerX * scale);
    const translateY = Math.round(stageHeight / 2 - centerY * scale);
    return {
      iframeWidth: viewportWidth,
      iframeHeight,
      scale,
      translateX,
      translateY,
    };
  }

  const scaledWidth = viewportWidth * fitScale;
  const translateX = scaledWidth < stageWidth ? Math.round((stageWidth - scaledWidth) / 2) : 0;
  return {
    iframeWidth: viewportWidth,
    iframeHeight,
    scale: fitScale,
    translateX,
    translateY: 0,
  };
}
