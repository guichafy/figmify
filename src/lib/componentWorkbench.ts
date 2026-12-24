// Pure classification, preview-mode, and React DevTools-style viewport helpers
// for the component catalog view.
// Tested directly with `node --experimental-strip-types` (no JSX, no enum).

import type { ComponentColors, StyleEvidence } from "./connectColor.ts";
import type {
  ComponentStylePlan,
  DesignSystemProfile,
  MetricValues,
  ScannedComponent,
  WorkbenchPreviewSnapshot,
} from "../types/index.ts";

export type WorkbenchComponentGroup = "design-system" | "project";
export type WorkbenchViewportPreset = "desktop" | "tablet" | "mobile";
export type WorkbenchInspectViewMode = "context" | "focus";
export type WorkbenchPreviewKind = "live" | "simulated" | "unavailable";

export function appearanceProps(props: Record<string, string>) {
  return Object.fromEntries(Object.entries(props).filter(([name, value]) =>
    ["variant", "size", "tone", "color", "disabled", "severity"].includes(name) && value !== ""));
}

export type LinkedReading = Pick<InspectorStateSnapshot, "colors" | "metrics" | "evidence"> & { issue?: string };
export type MeasureLinks = (
  queries: { componentId: string; comparison: Record<string, string> }[],
  plans: Record<string, ComponentStylePlan>,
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
