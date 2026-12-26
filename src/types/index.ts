export type DocumentRole = "screen" | "design_system" | "clipboard";

export interface RgbaColor {
  r: number;
  g: number;
  b: number;
  a: number;
}

export interface GradientStop {
  position: number;
  color: RgbaColor;
}

export interface Paint {
  paintType: string;
  visible: boolean;
  opacity: number;
  color: RgbaColor | null;
  imageHash: string | null;
  boundVariable: string | null;
  gradientStops?: GradientStop[];
  gradientTransform?: [number, number, number, number, number, number] | null;
  imageScaleMode?: string | null;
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

export interface GridTrack {
  id: string;
  kind: "FIXED" | "FLEX" | "HUG";
  value: number;
}

export interface Grid {
  columns: GridTrack[];
  rows: GridTrack[];
  columnGap: number;
  rowGap: number;
  columnAnchor?: string | null;
  rowAnchor?: string | null;
  columnSpan: number;
  rowSpan: number;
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

export interface StyledTextSegment {
  italic?: boolean;
  start: number;
  end: number;
  fontFamily: string | null;
  fontWeight: number | null;
  fontSize: number | null;
  color: RgbaColor | null;
}

export interface TextStyle {
  characters: string;
  fontFamily: string;
  fontStyle: string;
  fontWeight: number;
  fontSize: number;
  lineHeight: number | null;
  /** Multiple of the font size, when Figma saved the line height that way. */
  lineHeightRatio?: number;
  letterSpacing: number | null;
  /** Multiple of the font size, when Figma saved the letter spacing as a percentage. */
  letterSpacingRatio?: number;
  textAlign: string;
  styledSegments?: StyledTextSegment[];
  /** The shared style this text follows. Its typography is already in the other fields. */
  sharedStyle?: { id: string; name: string | null };
  /** The box follows the text, so only the typed breaks start a new line. */
  autoWidth?: boolean;
  maxLines?: number;
}

export interface NodeConstraints {
  horizontal: string;
  vertical: string;
}

export interface VectorPathData {
  data: string;
  windingRule: "nonzero" | "evenodd" | string;
  isStroke: boolean;
  strokeCap?: string | null;
  strokeJoin?: string | null;
}

export interface VectorVertex {
  x: number;
  y: number;
  strokeCap: string | null;
  strokeJoin: string | null;
  cornerRadius: number;
}

export interface VectorSegment {
  start: number;
  end: number;
  tangentStartX: number;
  tangentStartY: number;
  tangentEndX: number;
  tangentEndY: number;
}

export interface VectorRegion {
  windingRule: string;
  loops: number[][];
}

export interface VectorNetwork {
  vertices: VectorVertex[];
  segments: VectorSegment[];
  regions: VectorRegion[];
  /** Size of the layer when it was drawn. The points stay in it after the layer is scaled. */
  drawnSize?: [number, number];
}

export interface ComponentPropDef {
  id: string;
  name: string;
  propType: "VARIANT" | "BOOLEAN" | "TEXT" | "INSTANCE_SWAP" | string;
  defaultValue: unknown;
  preferredValues: string[];
}

export interface InstanceRef {
  symbolId: string | null;
  componentKey: string | null;
  /** The main component. In a set, this is the variant ("Style=Text, Icon=On"). */
  componentName: string | null;
  /** The set of the variant ("Button"). */
  setName?: string | null;
  resolution: "local" | "cross_file_ds" | "code_connect_only" | "unresolved_external" | string;
  sourceDocId: string | null;
  overrides: Record<string, unknown>;
  componentPropValues?: Record<string, unknown>;
}

export interface FigNode {
  conversions?: Record<string, { kind: string; sourcePath: string; sourceHash: string; nodeId?: string | null; variables: string[] }>;
  id: string;
  docId: string;
  name: string;
  nodeType: string;
  visible: boolean;
  locked?: boolean;
  clipsContent?: boolean;
  grid?: Grid;
  liveControl?: boolean;
  layoutPositioning?: "AUTO" | "ABSOLUTE" | string;
  opacity: number;
  rotation?: number;
  blendMode?: string;
  isMask?: boolean;
  constraints?: NodeConstraints | null;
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
  /** Names of the shared color styles of the fills and strokes. */
  colorStyles?: string[];
  vectorPaths?: VectorPathData[];
  vectorNetwork?: VectorNetwork | null;
  activeModeId?: string | null;
  activeModes?: Record<string, string>;
  variantProperties?: Record<string, string>;
  componentPropDefs?: ComponentPropDef[];
  componentPropRefs?: Record<string, string>;
  interactions?: PrototypeLink[];
  flowStart?: FlowStart | null;
  /** Only when the ellipse is a ring, a slice or an open arc. Angles in radians, clockwise from the right side. */
  arc?: EllipseArc;
  /** Flip inside the box of the layer, applied before the rotation. */
  mirror?: "HORIZONTAL" | "VERTICAL";
  children: FigNode[];
}

export interface EllipseArc {
  start: number;
  end: number;
  /** Size of the hole in relation to the ellipse, from 0 to 1. */
  innerRadius: number;
}

/** Mirrors `figma/prototype.rs`. */
export interface PrototypeLink {
  /** Empty for a new link. Rust assigns the ID. */
  id: string;
  trigger: string;
  action: "NAVIGATE" | "BACK" | string;
  destinationId: string | null;
  transition: string;
  durationMs: number;
  easing: string;
  /** Wait of an `AFTER_TIMEOUT` link. */
  timeoutMs?: number | null;
  inherited?: boolean;
  /** Original Figma interaction. Send it back untouched so no field is lost. */
  source?: unknown;
}

export interface FlowStart {
  name: string;
  description?: string;
  position?: string;
}

export interface VariableMode {
  modeId: string;
  name: string;
}

export interface VariableCollection {
  id: string;
  name: string;
  defaultModeId: string;
  modes: VariableMode[];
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

export type ColorFormula =
  | { kind: "alpha"; base: string; percent: number }
  | { kind: "mix"; base: string; other: string; percent: number }
  | { kind: "alias"; base: string };

export interface RawFigmaVariable {
  colorFormulas?: Record<string, ColorFormula>;
  id: string;
  docId: string;
  name: string;
  collectionId?: string;
  collectionName: string;
  valueType: string;
  value: unknown;
  modeValues: Record<string, unknown>;
  aliasTarget?: string | null;
}

export interface RawFigmaStyle {
  id: string;
  docId: string;
  name: string;
  styleType: "FILL" | "TEXT" | string;
  value: unknown;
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
  internalSets?: FigNode[];
  components: ComponentCatalogEntry[];
  variables: RawFigmaVariable[];
  styles?: RawFigmaStyle[];
  variableCollections?: VariableCollection[];
  /** Instances shown without layers because the file has more of them than the editor opens. */
  closedInstances?: number;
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
  storybookId?: string | null;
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
  shape?: string;
  codeConnect: MatchedCodeConnect | null;
  instanceResolution: string | null;
  componentKey: string | null;
  children: DesignIRNode[];
}

export interface UnmappedComponentReport {
  nodeId: string;
  figmaName: string;
  variant?: string | null;
  componentKey: string | null;
  resolution: string;
  suggestedKind?: "obra_custom" | "shadcn_registry_item" | string | null;
  suggestedItem?: string | null;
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
  /** Icons and logos, which stay out of the coverage. */
  iconInstances?: number;
  /** `null` when the frame has no component to link. */
  coveragePercent: number | null;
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
  fonts?: { family: string; weights: number[]; texts: number; missing: boolean }[];
  llmMarkdown: string;
  /** Parts to implement one at a time, only when the description is too long for one request. */
  sections?: { id: string; name: string; width: number; height: number; layers: number }[];
}

export type TokenSourceKind =
  | "figma_variable"
  | "figma_style"
  | "inferred_layer"
  | "profile"
  | "repo"
  | string;

export interface DesignToken {
  id: string;
  name: string;
  cssVar: string;
  collection: string;
  tokenType: string;
  value: string;
  sourceDoc: string;
  sourceDocId?: string | null;
  collectionId?: string | null;
  rawValueType?: "COLOR" | "FLOAT" | "STRING" | "BOOLEAN" | string | null;
  sourceKind?: TokenSourceKind;
  modeValues?: Record<string, string>;
  aliasOf?: string | null;
  mappedCodeToken?: string | null;
  usageHint?: string | null;
  /** Seen in a screen of the open documents. */
  inUse?: boolean;
}

export interface ObservedLayerToken {
  kind: "color" | "typography" | "radius" | "spacing" | string;
  value: string;
  count: number;
  roles: string[];
  sampleLayers: string[];
  suggestedCssVar: string;
}

/** A screen of an imported design and the page that it can become. Mirrors `design_start.rs`. */
export interface DesignScreen {
  docId: string;
  nodeId: string;
  name: string;
  /** Address after `#`, such as `/sign-in`. */
  path: string;
  file: string;
}

export interface DesignLook {
  light: boolean;
  colors: Record<string, string>;
  css: string;
  /** How many colors changed to be legible. */
  adjusted: number;
}

export interface DesignPlan {
  screens: DesignScreen[];
  look: DesignLook | null;
}

export interface DesignStarted {
  workspace: WorkspaceSnapshot;
  screens: DesignScreen[];
}

export interface TokenExportBundle {
  tokens: DesignToken[];
  observedTokens?: ObservedLayerToken[];
  dtcgJson: string;
  cssVariables: string;
  tailwindTheme: string;
  shadcnCss?: string;
}

export interface ThemeSample {
  metrics: ThemeMetrics;
  styleTokens: Record<string, string>;
  lightTokens: Record<string, string>;
  darkTokens: Record<string, string>;
}

export interface SavedThemeValues extends Omit<ThemeSample, "styleTokens"> {
  style: string;
  shadow: number | null;
  iconLibrary: string | null;
}

export interface ThemeFavorite {
  origin: "figmify" | "shadcn" | "saved";
  id: string;
}

export interface SavedThemeCatalog {
  version: 1;
  revision: string;
  temporary: boolean;
  themes: { id: string; name: string; values: SavedThemeValues }[];
  favorites: ThemeFavorite[];
}

export type SavedThemeOperation =
  | { type: "saveCopy"; name: string; values: SavedThemeValues }
  | { type: "rename"; id: string; name: string }
  | ({ type: "favorite"; value: boolean } & ThemeFavorite)
  | { type: "delete"; id: string };

export interface ThemeSuggestion extends ThemeSample {
  style: string;
  baseColor: string;
  accentTheme: string;
  lightOverrides: Record<string, string>;
  darkOverrides: Record<string, string>;
}

export interface OfficialThemePreset extends ThemeSample {
  id: string;
  name: string;
  source: string;
  code: string;
  values: ThemeImportResult;
}

export interface ThemeContext extends ThemeSample {
  officialPresets: OfficialThemePreset[];
  styleMetrics: Record<string, ThemeMetrics>;
  gallery: ThemeSuggestion[];
  docId: string | null;
  frameId: string | null;
  targetDocId: string | null;
  targetName: string | null;
  themeCollectionId: string | null;
  styleCollectionId: string | null;
  themeModeId: string | null;
  styleModeId: string | null;
  mixedModes: boolean;
  colorMode: string;
  style: string;
  radius: string;
  font: string | null;
  shadow: number | null;
  detectedShadcn: DetectedShadcnConfig | null;
  base: "radix" | "base";
  canSync: boolean;
  sourceRevision: string;
}

export interface ThemeMetrics {
  radiusControl: number;
  radiusCard: number;
  radiusBadge: number;
  spacingControlX: number;
  spacingControlY: number;
  spacingCard: number;
  spacingGap: number;
  sizeControlSm: number;
  sizeControlMd: number;
  sizeControlLg: number;
  fontSans: string;
}

export type DensityMetric = Extract<keyof ThemeMetrics, `spacing${string}` | `sizeControl${string}`>;
export type MetricOverrides = Partial<Record<DensityMetric, number>>;

export type ThemeImportKind = "preset" | "css";

export interface ThemeImportResult {
  sourceVersion: string | null;
  font: string | null;
  radiusSource: "style" | null;
  style: string | null;
  baseColor: string | null;
  accentTheme: string | null;
  radius: string | null;
  iconLibrary: string | null;
  base: "radix" | "base" | null;
  lightCss: Record<string, string>;
  darkCss: Record<string, string>;
  ignored: string[];
  incompatible: string[];
}

export interface ShadcnThemeInput {
  saved?: SavedThemeValues;
  metricOverrides?: MetricOverrides;
  radiusSource?: "current" | "style" | "custom";
  sourceRevision?: string;
  docId?: string | null;
  frameId?: string | null;
  edits?: string[];
  siteMode?: "dark" | "light";
  font?: string;
  shadow?: number;
  css?: string | null;
  presetText?: string | null;
  style?: string | null;
  baseColor?: string | null;
  accentTheme?: string | null;
  radius?: string | null;
  iconLibrary?: string | null;
  base?: string | null;
  activeColorMode?: "light" | "dark" | null;
  syncToCode?: boolean;
}

export interface ThemeChange {
  docId: string;
  docName: string;
  collectionId: string;
  modeId: string;
  variableId: string | null;
  frameId: string | null;
  frameName: string | null;
  mode: string;
  token: string;
  before: string | null;
  after: string;
  conversion: string | null;
  derived: boolean;
}

export interface ThemeContrastPair {
  mode: "light" | "dark";
  foreground: string;
  background: string;
  ratio: number;
  minimum: number;
  grade: "fail" | "AA" | "AAA" | "pass";
  suggestion: { color: string; ratio: number } | null;
}

export interface ShadcnThemePreview {
  shadow: number | null;
  cssDeclarations: string;
  codeReview: {
    compatible: boolean;
    warnings: string[];
    files: { path: string; kind: "create" | "update"; changes: string[] }[];
  } | null;
  metrics: ThemeMetrics;
  changes: ThemeChange[];
  affectedFrames: { docId: string; docName: string; frameId: string; frameName: string }[];
  profileChanges: ThemeChange[];
  reviewId: string;
  requiresReview: boolean;
  warnings: string[];
  styleTokens: Record<string, string>;
  lightCss: Record<string, string>;
  darkCss: Record<string, string>;
  style: string;
  iconLibrary: string | null;
  base: string | null;
  radius: string | null;
  lightTokens: Record<string, string>;
  darkTokens: Record<string, string>;
  contrastPairs: ThemeContrastPair[];
  contrastWarnings: string[];
  baseMismatchWarning: string | null;
  ignoredTokens: string[];
}

export interface ApplyShadcnThemeResult {
  workspace: WorkspaceSnapshot;
  preview: ShadcnThemePreview;
  syncedFiles: string[];
}

export interface TokenMappingEntry {
  id: string;
  figmaTokenName: string;
  figmaCollection: string | null;
  tokenType: string;
  codeToken: string;
  usageHint: string | null;
  modeValues: Record<string, string>;
  source: "manual" | "auto_discovered" | "agent_suggested" | "inferred_layer" | string;
  notes: string | null;
}

export interface DesignSystemTokenConfig {
  format: "tailwind-v4" | "shadcn-css-vars" | "css-vars" | "dtcg-json" | "custom" | string;
  targetFiles: string[];
  cssPrefix: string | null;
  modeStrategy: "class-dark" | "data-theme" | "media" | "none" | string;
  mappings: TokenMappingEntry[];
  notes: string | null;
}

export interface TokenProposalMapping {
  figmaTokenName: string;
  figmaCollection: string | null;
  tokenType: string;
  codeToken: string;
  usageHint: string | null;
  modeValues: Record<string, string>;
  action: "map_existing" | "create_in_code" | "update_value";
  reason: string | null;
  inferredFromLayers: boolean;
}

export interface TokenBaseline {
  format: string;
  targetFiles: string[];
  tokens: {
    figmaTokenName: string;
    figmaCollection: string | null;
    tokenType: string;
    modeValues: Record<string, string>;
    /** The link found in the project. Null when there is none or when a person already saved one. */
    codeToken: string | null;
    usageHint: string | null;
    /** The project declares another value for the link. */
    differs: boolean;
    inferredFromLayers: boolean;
  }[];
}

export interface TokenProposal {
  summary: string | null;
  format: string;
  targetFiles: string[];
  cssPrefix: string | null;
  modeStrategy: string;
  notes: string | null;
  mappings: TokenProposalMapping[];
  plannedCodeChanges: string[];
  warnings: string[];
}

export type TypographyKey = "fontFamily" | "fontSize" | "fontWeight" | "lineHeight" | "letterSpacing";
export type MetricKey = TypographyKey | "rowGap" | "columnGap"
  | "paddingTop" | "paddingRight" | "paddingBottom" | "paddingLeft"
  | "borderTopLeftRadius" | "borderTopRightRadius" | "borderBottomRightRadius" | "borderBottomLeftRadius";
export type MetricKind = TypographyKey | "spacing" | "radius";
export type MetricValues = Partial<Record<MetricKey, string | null>>;
export type StyleChannel = "background" | "text" | "border" | MetricKey;

export interface ComponentStylePlan {
  revision: string;
  filePath: string;
  tokens: string[];
  metricTokens: Record<string, MetricKind>;
  edits: {
    channel: StyleChannel;
    metric?: {
      kind: MetricKind;
      affects: MetricKey[];
      template: string;
      slot: number;
      numeric: boolean;
      prefix: string | null;
    } | null;
    property: string;
    tag: string;
    before: string;
    line: number;
  }[];
}

export interface ComponentStyleChange {
  componentId: string;
  revision: string;
  edits: { edit: number; token: string }[];
}

export interface RepoTokenEntry {
  name: string;
  value: string;
  tokenType: string;
  filePath: string;
  mode: string;
}

export interface RepoTokensScan {
  matches?: TokenMatch[];
  repoPath: string;
  detectedFormat: string;
  detectedModeStrategy: string;
  targetFiles: string[];
  cssPrefix: string | null;
  repoTokens: RepoTokenEntry[];
  suggestedMappings: TokenMappingEntry[];
  warnings: string[];
}

export interface UpdateDsTokenConfigInput {
  tokenConfig: DesignSystemTokenConfig;
  referenceTokens?: DesignToken[] | null;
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
  sourcePreview: string;
}

export type ComponentLibrary = "radix" | "base" | "aria";

export interface ComponentLibraries {
  declared: ComponentLibrary[];
  byFile: Record<string, ComponentLibrary[]>;
}

export interface ComponentCatalog {
  localComponents: ScannedComponent[];
  libraries?: ComponentLibraries;
}

export type WorkbenchPreviewStatus =
  | "stopped"
  | "starting"
  | "running"
  | "stopping"
  | "error";

export interface WorkbenchPreviewLogLine {
  id: number;
  stream: "stdout" | "stderr" | "system";
  text: string;
}

export interface WorkbenchPreviewPlan {
  repoPath: string;
  projectRootRelative: string;
  frameworkLabel: string;
  viteConfigFile: string | null;
  entryHtmlFile: string;
  displayCommand: string;
  dependenciesInstalled: boolean;
  revision: string;
  trusted: boolean;
  /** False when the Vite configuration cannot be checked, so every start asks again. */
  approvalLasts: boolean;
  warnings: string[];
}

export interface WorkbenchPreviewSnapshot {
  repoPath: string | null;
  status: WorkbenchPreviewStatus;
  baseUrl: string | null;
  port: number | null;
  token: string | null;
  error: string | null;
  unsupportedReason: string | null;
  plan: WorkbenchPreviewPlan | null;
  logs: WorkbenchPreviewLogLine[];
}

export type AgentProvider = "devin" | "claude_code" | "codex" | "custom";

export type AgentPermissionMode = "manual" | "edit" | "smart" | "bypass";

export interface DetectedAgent {
  provider: Exclude<AgentProvider, "custom">;
  ready: boolean;
  adapterPath: string | null;
  cliPath: string | null;
  usesNpxFallback: boolean;
  npxPackage: string | null;
  npxTrusted: boolean;
}

export interface AgentDiagnosticReport {
  executable: boolean;
  directories: string[];
  login: boolean | null;
  acp: boolean;
  version: string | null;
  mcpTools: number | null;
  needsApproval: boolean;
}

export interface AcpHarnessConfig {
  provider?: AgentProvider;
  binary: string;
  args: string[];
  permissionMode?: AgentPermissionMode;
  model: string | null;
  agentType: string | null;
  useMockAgent: boolean;
  attachMcpServer: boolean;
  env: Record<string, string>;
  approveNpxFallback?: boolean;
}

export interface AcpConfigUpdate {
  config: AcpHarnessConfig;
  detectedAgents: DetectedAgent[];
  reconnect: boolean;
  resetPreview: boolean;
}

export interface AcpSetting {
  id: string;
  name: string;
  category: string | null;
  current: string;
  choices: {
    value: string;
    name: string;
    group: string | null;
    description: string | null;
    supportsImages: boolean | null;
  }[];
  optionType?: "select" | "boolean";
}

export interface AgentInventory {
  provider: AgentProvider;
  skills: { name: string; provider: string | null; triggers: string[] }[] | null;
  servers: { name: string; transport: string | null; enabled: boolean | null }[] | null;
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
  mcpLive: boolean;
  devtoolsAttached: boolean;
  /** MCP servers of the Design System sent to this session. */
  designMcps: string[];
  details: {
    options: AcpSetting[];
    commands: { name: string; category: string | null; description?: string | null }[] | null;
    plugins: { name: string; version: string | null; skills: string[] }[] | null;
    capabilities: string[];
    mcpTools: string[];
    usage: { used: number; size: number } | null;
  };
}

export interface AcpConfigOptionUpdate {
  session: AcpSessionInfo;
  config: AcpHarnessConfig | null;
}

export interface PermissionOption {
  optionId: string;
  name: string;
  kind: string;
}

export type AcpUiEvent =
  | { eventType: "connected"; info: AcpSessionInfo }
  | { eventType: "session_changed"; info: AcpSessionInfo }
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
      full_command?: string | null;
      full_function?: string | null;
      options: PermissionOption[];
    }
  | { eventType: "file_written"; path: string; bytes: number }
  | { eventType: "turn_completed"; session_id: string; stop_reason: string }
  | { eventType: "raw_wire_log"; direction: string; payload: string }
  | { eventType: "disconnected"; reason: string }
  | { eventType: "error"; message: string };

export type DesignSystemSpec =
  | "proprietary-ds"
  | "shadcn-registry"
  | "npm-package"
  | "local-custom"
  | string;
export type PrimitiveEngine =
  | "proprietary"
  | "radix-ui"
  | "base-ui"
  | "react-aria"
  | "native"
  | string;

export interface DetectedShadcnConfig {
  style: string | null;
  uiAlias: string;
  utilsAlias: string | null;
  tailwindCss?: string | null;
  cssVariables?: boolean | null;
  registries: string[];
  base: "base" | "radix" | "aria" | null;
  iconLibrary: string | null;
  rtl: boolean | null;
  tsx: boolean | null;
  rsc: boolean | null;
}

export interface ShadcnRegistry {
  name: string;
  description: string;
  homepage: string | null;
  items: number | null;
  unavailable: boolean;
  featured: boolean;
}

export interface ShadcnItem {
  id: string;
  kind: string;
  description: string;
}

export interface ShadcnSearchPage {
  items: ShadcnItem[];
  total: number;
  next: number | null;
  failed: string[];
}

export interface ShadcnItemDetail {
  id: string;
  title: string;
  description: string;
  /** What the registry asks the person to do, as plain text. */
  docs: string;
  files: { path: string; content: string }[];
  dependencies: string[];
  registryDependencies: string[];
  /** Empty when the item does not say. */
  bases: ("base" | "radix" | "aria")[];
}

/** Packages that the project's current install approval does not cover. */
export interface PendingInstall {
  command: string;
  revision: string;
}

export interface ShadcnAddPlan {
  command: string;
  files: { path: string; action: "create" | "overwrite" | "skip" }[];
  dependencies: string[];
  other: string[];
  /** Style sheets of the items that the main one of the project does not import. */
  unimportedStyles: string[];
  pendingInstall: PendingInstall | null;
  revision: string;
}

export interface ShadcnAddOutcome {
  workspace: WorkspaceSnapshot;
  created: string[];
  replaced: string[];
  kept: string[];
}

export interface OwnRegistry {
  name: string | null;
  homepage: string | null;
  items: { name: string; kind: string }[];
  problems: string[];
  built: boolean;
}

export interface ShadcnProject {
  package: string;
  initCommand: string;
  buildCommand: string;
  initBlocked: string | null;
  pendingInstall: PendingInstall | null;
  registry: OwnRegistry | null;
}

export interface ToolkitSkill {
  id: string;
  summary: string;
  source: string;
  commit: string;
  docs: string;
  audit: string;
  warning: string | null;
  active: boolean;
  installed: "yes" | "partial" | "no";
}

export interface ToolkitServer {
  id: string;
  summary: string;
  package: string;
  docs: string;
  warning: string | null;
  active: boolean;
}

export interface DesignToolkit {
  skills: ToolkitSkill[];
  servers: ToolkitServer[];
  customized: boolean;
  installer: string;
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
  tokenConfig?: DesignSystemTokenConfig;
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
  detectedBases: ComponentLibrary[];
}

export interface HistoryStatus {
  canUndo: boolean;
  canRedo: boolean;
  undoLabel: string | null;
  redoLabel: string | null;
  undoCount: number;
  redoCount: number;
  dirty: boolean;
  lastAiNodeIds: string[];
}

export interface NodePositionDelta {
  nodeId: string;
  x: number;
  y: number;
  absolute?: boolean;
}

export interface CreateNodeSpec {
  name?: string | null;
  nodeType: string;
  x: number;
  y: number;
  width: number;
  height: number;
  cornerRadius?: number;
  fills?: Paint[] | null;
  strokes?: Paint[] | null;
  strokeWeight?: number | null;
  effects?: Effect[] | null;
  autoLayout?: AutoLayout | null;
  text?: TextStyle | null;
  clipsContent?: boolean | null;
  grid?: Grid;
  liveControl?: boolean;
  layoutPositioning?: string | null;
  componentKey?: string | null;
  instanceRef?: InstanceRef | null;
  boundVariables?: Record<string, string> | null;
}

export interface TextPatch {
  characters?: string;
  fontFamily?: string;
  fontStyle?: string;
  fontWeight?: number;
  fontSize?: number;
  lineHeight?: number;
  letterSpacing?: number;
  textAlign?: string;
}

export interface NodePatch {
  name?: string;
  visible?: boolean;
  locked?: boolean;
  clipsContent?: boolean;
  grid?: Grid;
  liveControl?: boolean;
  layoutPositioning?: string;
  opacity?: number;
  rotation?: number;
  blendMode?: string;
  isMask?: boolean;
  activeModeId?: string;
  x?: number;
  y?: number;
  width?: number;
  height?: number;
  cornerRadius?: number;
  cornerRadii?: [number, number, number, number];
  fills?: Paint[];
  strokes?: Paint[];
  strokeWeight?: number;
  effects?: Effect[];
  autoLayout?: AutoLayout;
  clearAutoLayout?: boolean;
  text?: TextPatch;
  boundVariables?: Record<string, string>;
  interactions?: PrototypeLink[];
  flowStart?: FlowStart;
  clearFlowStart?: boolean;
}

export interface VariableUpdate {
  collectionName: string;
  variableName: string;
  valueType: "COLOR" | "FLOAT" | "STRING" | "BOOLEAN" | string;
  modeValues: Record<string, unknown>;
}

export type EditorOp =
  | { op: "create_node"; parentId: string; index?: number | null; spec: CreateNodeSpec }
  | { op: "update_node"; nodeId: string; patch: NodePatch }
  | { op: "move_nodes"; moves: NodePositionDelta[] }
  | { op: "resize_node"; nodeId: string; x: number; y: number; width: number; height: number }
  | { op: "delete_nodes"; nodeIds: string[] }
  | { op: "duplicate_nodes"; nodeIds: string[]; offsetX?: number | null; offsetY?: number | null }
  | { op: "reparent_node"; nodeId: string; newParentId: string; index?: number | null }
  | { op: "group_nodes"; nodeIds: string[]; name?: string | null }
  | { op: "ungroup_node"; nodeId: string }
  | { op: "toggle_auto_layout"; nodeId: string; enabled: boolean; direction?: string | null }
  | { op: "bind_fill_token"; nodeId: string; tokenName?: string | null; color?: RgbaColor | null }
  | {
      op: "insert_ds_component";
      parentId: string;
      componentName: string;
      figmaName: string;
      componentKey?: string | null;
      x: number;
      y: number;
      width?: number | null;
      height?: number | null;
      primaryHex?: string | null;
      labelText?: string | null;
      tokenName?: string | null;
    }
  | { op: "create_page"; name: string }
  | { op: "rename_page"; pageId: string; name: string }
  | { op: "create_component"; nodeId: string; name?: string | null }
  | { op: "create_component_set"; nodeId: string; name?: string | null }
  | { op: "add_variant_to_set"; setId: string; variantProps: Record<string, string> }
  | { op: "detach_instance"; nodeId: string }
  | { op: "set_variable_mode"; nodeId: string; modeId: string }
  | { op: "set_collection_mode"; nodeId: string; collectionId: string; modeId: string }
  | { op: "update_document_variables"; updates: VariableUpdate[]; createMissing?: boolean }
  | { op: "set_instance_property"; nodeId: string; propName: string; value: unknown };

export interface VariantOptionSummary {
  symbolId: string;
  name: string;
  componentKey: string | null;
  properties: Record<string, string>;
}

export interface ComponentSetInfo {
  setId: string;
  setName: string;
  docId: string;
  /** Name of its page. Absent in the hidden library of the file. */
  page?: string;
  properties: Record<string, string[]>;
  propDefs?: ComponentPropDef[];
  variants: VariantOptionSummary[];
}

export interface ExportAssetResult {
  path: string;
  format: string;
  bytesWritten: number;
}

export interface TransactionRequest {
  docId: string;
  label: string;
  source?: "user" | "ai_mcp" | "system";
  coalesceKey?: string | null;
  ops: EditorOp[];
}

export interface ApplyOpsOutcome {
  createdNodeIds: string[];
  mutatedNodeIds: string[];
  deletedNodeIds: string[];
  primarySelectedId: string | null;
}

export interface TransactionResponse {
  outcome: ApplyOpsOutcome;
  history: HistoryStatus;
}

export interface EditorDispatchResult {
  workspace: WorkspaceSnapshot;
  transaction: TransactionResponse;
}

export interface SaveFigResult {
  path: string;
  bytesWritten: number;
  roundtripPreserved: boolean;
}

export interface SaveFigResponse {
  result: SaveFigResult;
  workspace: WorkspaceSnapshot;
  warning: string | null;
}

export interface FigmaClipboardExport {
  html: string;
  plainText: string;
  nodeCount: number;
}

export interface WorkspaceVariableCollection {
  docId: string;
  docName: string;
  id: string;
  name: string;
  defaultModeId: string;
  modes: VariableMode[];
  variableCount: number;
}

export interface WorkspaceSnapshot {
  documents: ParsedFigDocument[];
  history?: Record<string, HistoryStatus>;
  componentSets?: ComponentSetInfo[];
  availableModes?: VariableMode[];
  variableCollections?: WorkspaceVariableCollection[];
  targetRepoPath: string | null;
  isFigmifyApp?: boolean;
  activeDesignSystemId: string;
  designSystems: DesignSystemProfile[];
  detectedShadcn: DetectedShadcnConfig | null;
  codeConnect: CodeConnectRegistry;
  componentCatalog: ComponentCatalog;
  acpConfig: AcpHarnessConfig;
  detectedAgents: DetectedAgent[];
}

export type StudioTab = "canvas" | "code";
export type CanvasPage = "canvas" | "prototype" | "tokens";

export interface ProjectSkill {
  id: string;
  title: string;
  reason: string;
  instruction: string;
  enabled: boolean;
  runs: number;
  source: "feedback" | "audit";
  lastSeen: string;
}

export type VisualIssue = "layout" | "color" | "typography";

export type AgentMode = "design" | "code";

export type AgentTaskKind = "general" | "design_diff" | "multi_pass" | "tokens_suggest" | "tokens_configure";

export interface ChatTarget {
  docId: string;
  nodeId: string;
  name: string;
}

export interface ChatTool {
  id: string;
  title: string;
  status: string;
}

export interface ChatPlanEntry {
  content: string;
  status: string;
}

export interface ChatTurn {
  id: string;
  mode: AgentMode;
  request: string;
  taskKind?: AgentTaskKind | null;
  target: ChatTarget | null;
  mock: boolean;
  response: string;
  tools: ChatTool[];
  files: string[];
  plan: ChatPlanEntry[];
  result?: AgentResult;
  error?: string;
}

export interface ChatThread {
  id: string;
  mode: AgentMode;
  title: string;
  createdAt: string;
  updatedAt: string;
  taskKind?: AgentTaskKind | null;
  turns: ChatTurn[];
}

export interface ChatSummary {
  id: string;
  mode: AgentMode;
  title: string;
  createdAt: string;
  updatedAt: string;
  turnCount: number;
  lastPreview: string;
  targetName?: string | null;
  taskKind?: AgentTaskKind | null;
}

export interface VisualReport {
  width: number;
  height: number;
  total: number;
  above16: number;
  pctAbove16: number;
  maeRgb: number;
  regionsTruncated: boolean;
  regions: {
    id: string; name: string; x: number; y: number; width: number; height: number;
    above16: number; pctAbove16: number;
    sample?: { x: number; y: number; expected: string; actual: string };
  }[];
}

export interface VisualComparison {
  initial?: VisualReport | null;
  reference: string;
  comparisonImage?: string;
  final: VisualReport;
  checks: number;
  measurements: number[];
}

export interface CodeChange {
  path: string;
  kind: "added" | "modified" | "deleted";
}

export interface CodeCheckpoint {
  id: string;
  files: CodeChange[];
}

export interface ExperimentStatus {
  available: boolean;
  active: boolean;
  resume: boolean;
  files: CodeChange[];
  revision: string | null;
  reviewFailure: { reason: string; discardToken: string } | null;
}

export interface AgentResult {
  checkpoint?: CodeCheckpoint | null;
  comparison?: VisualComparison | null;
  model: string | null;
  /** The reasoning level, for agents that keep it apart from the model. */
  thoughtLevel?: string | null;
  /** Token tasks: what the agent was shown. Its proposal only has what differs from it. */
  tokenBaseline?: TokenBaseline | null;
  appliedSkills: string[];
  inputTokens: number | null;
  outputTokens: number | null;
  stopReason: string;
  warnings: string[];
  screenshot: string | null;
  screenshotPath?: string | null;
  activity: { completedTools: number; failedTools: number; filesWritten: string[] };
}

export interface TokenMatch {
  name: string;
  target: string | null;
  status: "matched" | "missing" | "framework-builtin";
  ambiguousWith: string[];
  ambiguousFrom: string[];
}

interface GroundingCandidate {
  component: string;
  importPath: string;
  file: string;
  exportType: string;
}

export interface DesignGrounding {
  components: {
    name: string;
    match: GroundingCandidate | null;
    matchedProps: string[];
    unmatchedProps: string[];
    ambiguousWith: GroundingCandidate[];
    staleOverride: boolean;
  }[];
  tokens: TokenMatch[];
  icons: {
    name: string;
    nodeIds: string[];
    matches: { source: string; export?: string; import: "url" | "component"; color: "currentColor" | "fixed" | "mixed" }[];
  }[];
}

interface DesignChange {
  id: string;
  path: string;
}

export interface DesignDiff {
  added: (DesignChange & { node: Record<string, unknown> })[];
  removed: DesignChange[];
  changed: (DesignChange & { fields: { field: string; before: unknown; after: unknown }[] })[];
}

export type LintPreset = "recommended" | "strict" | "accessibility";

export interface LintReport {
  total: number;
  findings: {
    nodeId: string;
    name: string;
    rule: string;
    message: string;
    severity: "error" | "warning" | "info";
    snap?: [number, number];
  }[];
}

export interface DesignGuide {
  name: string;
  swatches: string[];
}

export interface McpSessionActivity {
  enabled: boolean;
  calls: {
    tool: string;
    source: "canvas" | "code" | "external";
    durationMs: number;
    ok: boolean;
    docId: string | null;
    nodeIds: string[];
    payload: Record<string, string | number>;
  }[];
}
