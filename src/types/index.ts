export type DocumentRole = "screen" | "design_system" | "clipboard";

export interface RgbaColor {
  r: number;
  g: number;
  b: number;
  a: number;
}

export interface Paint {
  paintType: string;
  visible: boolean;
  opacity: number;
  color: RgbaColor | null;
  imageHash: string | null;
  boundVariable: string | null;
}

export interface Effect {
  effectType: string;
  visible: boolean;
  radius: number;
  offsetX: number;
  offsetY: number;
  spread: number;
  color: RgbaColor | null;
}

export interface AutoLayout {
  mode: string;
  spacing: number;
  paddingTop: number;
  paddingRight: number;
  paddingBottom: number;
  paddingLeft: number;
  primaryAlign: string;
  counterAlign: string;
  primarySizing: string;
  counterSizing: string;
  wrap: boolean;
}

export interface TextStyle {
  characters: string;
  fontFamily: string;
  fontStyle: string;
  fontWeight: number;
  fontSize: number;
  lineHeight: number | null;
  letterSpacing: number | null;
  textAlign: string;
}

export interface InstanceRef {
  symbolId: string | null;
  componentKey: string | null;
  componentName: string | null;
  resolution: "local" | "cross_file_ds" | "code_connect_only" | "unresolved_external" | string;
  sourceDocId: string | null;
  overrides: Record<string, unknown>;
}

export interface FigNode {
  id: string;
  docId: string;
  name: string;
  nodeType: string;
  visible: boolean;
  opacity: number;
  x: number;
  y: number;
  width: number;
  height: number;
  cornerRadius: number;
  cornerRadii: [number, number, number, number] | null;
  fills: Paint[];
  strokes: Paint[];
  strokeWeight: number;
  effects: Effect[];
  autoLayout: AutoLayout | null;
  text: TextStyle | null;
  componentKey: string | null;
  isComponentSet: boolean;
  instanceRef: InstanceRef | null;
  boundVariables: Record<string, string>;
  children: FigNode[];
}

export interface ComponentCatalogEntry {
  docId: string;
  docName: string;
  nodeId: string;
  name: string;
  componentKey: string | null;
  isComponentSet: boolean;
  width: number;
  height: number;
  description: string | null;
  variantProperties: string[];
}

export interface RawFigmaVariable {
  id: string;
  docId: string;
  name: string;
  collectionName: string;
  valueType: string;
  value: unknown;
  modeValues: Record<string, unknown>;
}

export interface ParsedFigDocument {
  id: string;
  name: string;
  filePath: string | null;
  role: DocumentRole;
  figmaVersion: number;
  magic: string;
  nodeCount: number;
  pages: FigNode[];
  components: ComponentCatalogEntry[];
  variables: RawFigmaVariable[];
  images: Record<string, string>;
  thumbnailDataUri: string | null;
}

export interface PropMapping {
  figmaProp: string;
  codeProp: string;
  propType: string;
  fixedValue: string | null;
  defaultValue: string | null;
}

export interface CodeConnectEntry {
  id: string;
  figmaComponentKey: string | null;
  figmaNamePattern: string;
  componentName: string;
  importPath: string;
  exportType: "named" | "default" | string;
  storybookId: string | null;
  propMappings: PropMapping[];
  slots: string[];
  notes: string | null;
  source: "manual" | "auto_discovered" | "agent_suggested" | string;
}

export interface CodeConnectRegistry {
  version: string;
  framework: string;
  styling: string;
  entries: CodeConnectEntry[];
}

export interface MatchedCodeConnect {
  entryId: string;
  componentName: string;
  importPath: string;
  exportType: string;
  resolvedProps: Record<string, string>;
  exampleUsage: string;
}

export interface DesignIRNode {
  id: string;
  name: string;
  kind: string;
  layoutClasses: string[];
  width: number;
  height: number;
  background: string | null;
  backgroundToken: string | null;
  border: string | null;
  cornerRadius: number | null;
  text: string | null;
  typography: string | null;
  codeConnect: MatchedCodeConnect | null;
  instanceResolution: string | null;
  componentKey: string | null;
  children: DesignIRNode[];
}

export interface UnmappedComponentReport {
  nodeId: string;
  figmaName: string;
  componentKey: string | null;
  resolution: string;
}

export interface TokenDriftFinding {
  nodeId: string;
  nodeName: string;
  property: string;
  rawValue: string;
  suggestedToken: string | null;
  suggestedValue: string | null;
  severity: string;
}

export interface DesignSystemAudit {
  frameId: string;
  frameName: string;
  totalNodes: number;
  totalInstances: number;
  mappedInstances: number;
  unmappedInstances: number;
  coveragePercent: number;
  unmappedComponents: UnmappedComponentReport[];
  boundTokensCount: number;
  hardcodedValuesCount: number;
  driftFindings: TokenDriftFinding[];
}

export interface DesignIRDocument {
  frameId: string;
  frameName: string;
  root: DesignIRNode;
  audit: DesignSystemAudit;
  usedImports: string[];
  llmMarkdown: string;
}

export interface DesignToken {
  id: string;
  name: string;
  cssVar: string;
  collection: string;
  tokenType: string;
  value: string;
  sourceDoc: string;
}

export interface TokenExportBundle {
  tokens: DesignToken[];
  dtcgJson: string;
  cssVariables: string;
  tailwindTheme: string;
}

export interface StorybookStoryEntry {
  id: string;
  title: string;
  name: string;
  entryType: string;
  importPath: string | null;
  tags: string[];
  iframeUrl: string;
}

export interface ComponentPropSpec {
  name: string;
  propType: string;
  required: boolean;
  options: string[];
  defaultValue: string | null;
}

export interface ScannedComponent {
  id: string;
  name: string;
  filePath: string;
  importPath: string;
  exportType: string;
  description: string | null;
  props: ComponentPropSpec[];
  storyFile: string | null;
  storybookId: string | null;
  sourcePreview: string;
}

export interface StorybookCatalog {
  mode: string;
  connectedUrl: string | null;
  externalStories: StorybookStoryEntry[];
  localComponents: ScannedComponent[];
}

export interface AcpHarnessConfig {
  binary: string;
  args: string[];
  model: string | null;
  agentType: string | null;
  useMockAgent: boolean;
  attachMcpServer: boolean;
  env: Record<string, string>;
}

export interface AcpSessionInfo {
  connected: boolean;
  sessionId: string | null;
  agentName: string | null;
  agentVersion: string | null;
  protocolVersion: number | null;
  cwd: string;
  isMock: boolean;
  mcpAttached: boolean;
}

export interface PermissionOption {
  optionId: string;
  name: string;
  kind: string;
}

export type AcpUiEvent =
  | { eventType: "connected"; info: AcpSessionInfo }
  | {
      eventType: "session_update";
      session_id: string;
      update_type: string;
      text: string | null;
      tool_call_id: string | null;
      tool_title: string | null;
      tool_status: string | null;
      raw: Record<string, unknown>;
    }
  | {
      eventType: "permission_request";
      request_id: string;
      session_id: string;
      tool_call_id: string | null;
      title: string;
      description: string | null;
      options: PermissionOption[];
    }
  | { eventType: "file_written"; path: string; bytes: number }
  | { eventType: "turn_completed"; session_id: string; stop_reason: string }
  | { eventType: "raw_wire_log"; direction: string; payload: string }
  | { eventType: "disconnected"; reason: string }
  | { eventType: "error"; message: string };

export type DesignSystemSpec =
  | "proprietary-ds"
  | "material-design"
  | "shadcn-registry"
  | "npm-package"
  | "local-custom"
  | string;
export type PrimitiveEngine =
  | "proprietary"
  | "material-ui"
  | "radix-ui"
  | "base-ui"
  | "react-aria"
  | "native"
  | string;

export interface DetectedShadcnConfig {
  style: string | null;
  uiAlias: string;
  utilsAlias: string | null;
  registries: Record<string, string>;
}

export interface DesignSystemProfile {
  id: string;
  name: string;
  description: string;
  brandColor: string;
  spec: DesignSystemSpec;
  registryUrl: string | null;
  packageScope: string;
  utilsImport: string | null;
  primitives: PrimitiveEngine;
  framework: string;
  styling: string;
  promptGuidelines: string;
  isBuiltin: boolean;
  codeConnect: CodeConnectRegistry;
  referenceTokens: DesignToken[];
  catalogComponents: ScannedComponent[];
}

export interface CreateDesignSystemInput {
  name: string;
  description: string;
  brandColor: string;
  spec: DesignSystemSpec;
  registryUrl: string | null;
  packageScope: string;
  utilsImport: string | null;
  primitives: PrimitiveEngine;
  styling: string;
  promptGuidelines: string;
  cloneFromId: string | null;
}

export interface UpdateDesignSystemInput {
  id: string;
  name: string;
  description: string;
  brandColor: string;
  spec: DesignSystemSpec;
  registryUrl: string | null;
  packageScope: string;
  utilsImport: string | null;
  primitives: PrimitiveEngine;
  styling: string;
  promptGuidelines: string;
}

export interface ImportRegistryResponse {
  workspace: WorkspaceSnapshot;
  importedCount: number;
  detectedPrimitives: string | null;
}

export interface WorkspaceSnapshot {
  documents: ParsedFigDocument[];
  targetRepoPath: string | null;
  activeDesignSystemId: string;
  designSystems: DesignSystemProfile[];
  detectedShadcn: DetectedShadcnConfig | null;
  codeConnect: CodeConnectRegistry;
  storybook: StorybookCatalog;
  acpConfig: AcpHarnessConfig;
  devinDetected: boolean;
  devinPath: string | null;
}

export type StudioTab = "canvas" | "code-connect" | "storybook" | "tokens" | "agent";
