import assert from "node:assert/strict";
import test from "node:test";
import {
  appearanceProps,
  unwrittenDefaults,
  buildWorkbenchAppUrl,
  classifyWorkbenchComponent,
  computeInspectorTransform,
  groupWorkbenchComponents,
  hasSimulatedPreview,
  isolatedProps,
  resolveWorkbenchPreviewKind,
} from "../src/lib/componentWorkbench.ts";

test("converts only mapped primitive values and leaves optional defaults to React", () => {
  const specs = [
    { name: "children", propType: "React.ReactNode", required: true },
    { name: "disabled", propType: "boolean" }, { name: "size", propType: "number" },
    { name: "variant", propType: "string", defaultValue: "primary" },
  ];
  assert.deepEqual(isolatedProps({ children: "<b>text</b>", disabled: "False", size: "1.5" }, [], specs),
    { children: "<b>text</b>", disabled: false, size: 1.5 });
  assert.equal(isolatedProps({}, [], specs), null);
  assert.equal(isolatedProps({ children: "text", disabled: "yes" }, [], specs), null);
  assert.equal(isolatedProps({ children: "text", size: "Infinity" }, [], specs), null);
  const variant = { name: "variant", propType: "'a' | 'b'", required: true, options: ["a", "b"], defaultValue: "a" };
  assert.equal(isolatedProps({}, [], [variant]), null);
  assert.equal(isolatedProps({ variant: "c" }, [], [variant]), null);
  assert.deepEqual(isolatedProps({ variant: "b" }, [], [variant]), { variant: "b" });
  assert.equal(isolatedProps({ icon: "name" }, [{ codeProp: "icon", propType: "React.ReactElement" }], []), null);
  for (const key of ["ref", "key", "onClick", "dangerouslySetInnerHTML", "__proto__", "constructor", "style"]) {
    assert.equal(isolatedProps({ [key]: "x" }, [], []), null);
  }
});

const acmeProfile = {
  id: "acme",
  name: "Acme Design System",
  description: "",
  brandColor: "#6366F1",
  spec: "local-custom",
  registryUrl: null,
  packageScope: "@/components/ui",
  utilsImport: null,
  primitives: "radix-ui",
  framework: "react",
  styling: "tailwind",
  promptGuidelines: "",
  isBuiltin: true,
  codeConnect: { version: "1.0", framework: "react", styling: "tailwind", entries: [] },
  referenceTokens: [],
  catalogComponents: [
    {
      id: "sample-button",
      name: "Button",
      filePath: "src/components/ui/Button.tsx",
      importPath: "@/components/ui/Button",
      exportType: "named",
      description: null,
      props: [],
      sourcePreview: "",
    },
    {
      id: "sample-metric-card",
      name: "MetricCard",
      filePath: "src/components/ui/MetricCard.tsx",
      importPath: "@/components/ui/MetricCard",
      exportType: "named",
      description: null,
      props: [],
      sourcePreview: "",
    },
  ],
};

function makeComp(overrides) {
  return {
    id: "repo-demo-0",
    name: "Demo",
    filePath: "src/Demo.tsx",
    importPath: "@/Demo",
    exportType: "named",
    description: null,
    props: [],
    sourcePreview: "",
    ...overrides,
  };
}

test("groups Design System primitives separately from App and landing page components", () => {
  const catalog = [
    makeComp({ id: "repo-app-0", name: "App", filePath: "src/App.tsx", importPath: "@/App" }),
    makeComp({ id: "repo-benefits-1", name: "BenefitsSection", filePath: "src/components/landing/BenefitsSection.tsx", importPath: "@/components/landing/BenefitsSection" }),
    makeComp({ id: "repo-button-2", name: "Button", filePath: "src/components/ui/Button.tsx", importPath: "@/components/ui/Button" }),
    makeComp({ id: "repo-scene-3", name: "ChristmasScene", filePath: "src/components/landing/ChristmasScene.tsx", importPath: "@/components/landing/ChristmasScene" }),
    makeComp({ id: "repo-stats-4", name: "StatsSection", filePath: "src/components/landing/StatsSection.tsx", importPath: "@/components/landing/StatsSection" }),
    makeComp({ id: "repo-badge-5", name: "StatusBadge", filePath: "src/components/ui/StatusBadge.tsx", importPath: "@/components/ui/StatusBadge" }),
    makeComp({ id: "repo-text-6", name: "TextLayer", filePath: "src/components/landing/TextLayer.tsx", importPath: "@/components/landing/TextLayer" }),
    makeComp({ id: "sample-metric-card", name: "MetricCard", filePath: "src/components/ui/MetricCard.tsx", importPath: "@/components/ui/MetricCard" }),
    makeComp({ id: "sample-textfield", name: "TextField", filePath: "src/components/ui/TextField.tsx", importPath: "@/components/ui/TextField" }),
  ];

  const { designSystem, project } = groupWorkbenchComponents(catalog, acmeProfile);
  assert.deepEqual(
    designSystem.map((c) => c.name),
    ["Button", "StatusBadge", "MetricCard", "TextField"],
  );
  assert.deepEqual(
    project.map((c) => c.name),
    ["App", "BenefitsSection", "ChristmasScene", "StatsSection", "TextLayer"],
  );
});

test("keeps App.tsx in project group even when profile packageScope is broad", () => {
  const broadProfile = { ...acmeProfile, packageScope: "@", catalogComponents: [] };
  const app = makeComp({ id: "repo-app-0", name: "App", filePath: "src/App.tsx", importPath: "@/App" });
  assert.equal(classifyWorkbenchComponent(app, broadProfile), "project");
});

test("identifies simulated primitives accurately and resolves preview priority", () => {
  assert.equal(hasSimulatedPreview("Button"), true);
  assert.equal(hasSimulatedPreview("StatusBadge"), true);
  assert.equal(hasSimulatedPreview("MetricCard"), true);
  assert.equal(hasSimulatedPreview("TextField"), true);
  assert.equal(hasSimulatedPreview("ChristmasScene"), false);
  assert.equal(hasSimulatedPreview("BenefitsSection"), false);
  assert.equal(hasSimulatedPreview("StatsSection"), false);
  assert.equal(hasSimulatedPreview("TextLayer"), false);
  assert.equal(hasSimulatedPreview("App"), false);

  assert.equal(
    resolveWorkbenchPreviewKind({
      componentName: "ChristmasScene",
      componentGroup: "project",
      isRepoComponent: true,
      livePreviewReady: false,
    }),
    "unavailable",
  );
  assert.equal(
    resolveWorkbenchPreviewKind({
      componentName: "ChristmasScene",
      componentGroup: "project",
      isRepoComponent: true,
      livePreviewReady: true,
    }),
    "live",
  );
  // Starting real preview for project components must NOT alter DS Button preview by default.
  assert.equal(
    resolveWorkbenchPreviewKind({
      componentName: "Button",
      componentGroup: "design-system",
      isRepoComponent: true,
      livePreviewReady: true,
      preferLiveForDesignSystem: false,
    }),
    "simulated",
  );
  assert.equal(
    resolveWorkbenchPreviewKind({
      componentName: "Button",
      componentGroup: "design-system",
      isRepoComponent: true,
      livePreviewReady: true,
      preferLiveForDesignSystem: true,
    }),
    "live",
  );
  assert.equal(
    resolveWorkbenchPreviewKind({
      componentName: "MetricCard",
      componentGroup: "design-system",
      isRepoComponent: false,
      livePreviewReady: true,
    }),
    "simulated",
  );
});

test("builds root app URL and computes stable context/focus transforms without iframe reflow", () => {
  assert.equal(
    buildWorkbenchAppUrl("http://127.0.0.1:54321/", "tok123"),
    "http://127.0.0.1:54321/?__figmify_token=tok123",
  );

  const context = computeInspectorTransform({
    stageWidth: 720,
    stageHeight: 440,
    viewportWidth: 1440,
    viewMode: "context",
    rect: { left: 830, top: 150, width: 510, height: 216 },
  });
  assert.equal(context.iframeWidth, 1440);
  assert.equal(context.scale, 0.5);
  assert.equal(context.translateX, 0);
  assert.equal(context.translateY, 0);

  const focus = computeInspectorTransform({
    stageWidth: 720,
    stageHeight: 440,
    viewportWidth: 1440,
    viewMode: "focus",
    rect: { left: 830, top: 150, width: 510, height: 216 },
  });
  // Iframe dimensions remain unchanged when toggling focus mode to avoid DOM reflow inside the app.
  assert.equal(focus.iframeWidth, context.iframeWidth);
  assert.equal(focus.iframeHeight, context.iframeHeight);
  assert.ok(focus.scale > context.scale);
  // Center of the focused rect should land at the horizontal center of the stage.
  const projectedCenterX = focus.translateX + (830 + 510 / 2) * focus.scale;
  assert.ok(Math.abs(projectedCenterX - 360) <= 2);
});

test("every visual variant axis takes part in picking the React instance", () => {
  const props = { variant: "outline", checked: "true", orientation: "vertical", density: "compact",
    active: "true", required: "true", value: "75", children: "Salvar", placeholder: "Nome" };
  assert.deepEqual(appearanceProps(props), { variant: "outline", checked: "true", orientation: "vertical",
    density: "compact", active: "true", required: "true", value: "75" });
  // A textual value is content, not appearance.
  assert.deepEqual(appearanceProps({ value: "R$ 24.890,50" }), {});
});

test("takes what an unwritten prop means from the link, except for a measured value", () => {
  assert.deepEqual(unwrittenDefaults([
    { codeProp: "variant", figmaProp: "variant", propType: "enum", defaultValue: "secondary" },
    { codeProp: "value", figmaProp: "value", propType: "number", defaultValue: "50" },
    { codeProp: "label", figmaProp: "label", propType: "string" },
  ]), { variant: "secondary" });
});
