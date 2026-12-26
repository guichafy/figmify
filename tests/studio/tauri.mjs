// Runs inside the page. Only mock the desktop boundary so navigation, IPC
// arguments, listeners and both chat controllers exercise the production build.
export function installTauri() {
  if (window.top !== window) return;
  const path = "/projects/Loja";
  let repoPath = path;
  const codeConnect = { version: "1.0", framework: "react", styling: "tailwind", entries: window.codeConnectEntries ?? [] };
  const defaultTokenConfig = {
    format: "shadcn-css-vars",
    targetFiles: [],
    cssPrefix: null,
    modeStrategy: "class-dark",
    mappings: [],
    notes: null,
  };
  const defaultDetectedAgents = [
    {
      provider: "devin",
      ready: true,
      adapterPath: "/usr/local/bin/devin",
      cliPath: null,
      usesNpxFallback: false,
      npxPackage: null,
      npxTrusted: false,
    },
    {
      provider: "claude_code",
      ready: true,
      adapterPath: null,
      cliPath: "/usr/local/bin/claude",
      usesNpxFallback: true,
      npxPackage: "@agentclientprotocol/claude-agent-acp@0.119.2",
      npxTrusted: false,
    },
    {
      provider: "codex",
      ready: true,
      adapterPath: null,
      cliPath: "/usr/local/bin/codex",
      usesNpxFallback: true,
      npxPackage: "@agentclientprotocol/codex-acp@2.16.1",
      npxTrusted: false,
    },
  ];
  const inferProvider = (cfg) => {
    if (cfg.provider) return cfg.provider;
    const stem = (cfg.binary || "")
      .trim()
      .split(/[/\\]/)
      .at(-1)
      ?.toLowerCase()
      .replace(/\.(exe|cmd|bat)$/, "") ?? "";
    if (stem === "devin" && (cfg.args ?? []).includes("acp")) return "devin";
    if (stem === "claude-agent-acp" || stem === "claude-code-acp") return "claude_code";
    if (stem === "codex-acp") return "codex";
    return "custom";
  };
  const agentNames = {
    devin: "Devin",
    claude_code: "Claude Code",
    codex: "Codex",
  };
  const agentNameFor = (cfg) => {
    if (cfg.useMockAgent) return "Simulador local";
    return agentNames[inferProvider(cfg)] ?? "Agente personalizado";
  };
  const modeOptions = {
    claude_code: {
      id: "mode", name: "Modo", category: "mode", current: "default", optionType: "select",
      choices: [{ value: "default", name: "Default", group: null, description: null, supportsImages: null }],
    },
    codex: {
      id: "mode", name: "Modo", category: "mode", current: "workspace-write", optionType: "select",
      choices: [{ value: "workspace-write", name: "Workspace Write", group: null, description: null, supportsImages: null }],
    },
  };
  const defaultModeOption = {
    id: "mode", name: "Modo", category: "mode", current: "accept-edits", optionType: "select",
    choices: [{ value: "accept-edits", name: "Code", group: null, description: null, supportsImages: null }],
  };
  const modeOptionFor = (cfg) => structuredClone(modeOptions[inferProvider(cfg)] ?? defaultModeOption);
  const workspace = {
    documents: [], history: {}, activeDesignSystemId: "shadcn", codeConnect,
    designSystems: [{
      id: "shadcn", name: "shadcn/ui", brandColor: "#18181b", spec: "shadcn-registry",
      primitives: "radix-ui", framework: "react", styling: "tailwind", isBuiltin: true,
      referenceTokens: [], tokenConfig: structuredClone(defaultTokenConfig), catalogComponents: [], packageScope: "@/components/ui", codeConnect,
    }],
    componentCatalog: { localComponents: [], libraries: { declared: [], byFile: {} } },
    acpConfig: {
      provider: "devin", binary: "devin", args: ["acp"], permissionMode: "manual",
      model: null, agentType: null, useMockAgent: false, attachMcpServer: true, env: {},
    },
    detectedAgents: structuredClone(defaultDetectedAgents),
  };
  let detectedSeeded = false;
  const currentDetectedAgents = () => {
    if (!detectedSeeded && window.detectedAgents) {
      workspace.detectedAgents = structuredClone(window.detectedAgents);
      detectedSeeded = true;
    }
    return structuredClone(workspace.detectedAgents);
  };
  const listeners = new Map();
  const sessions = new Map();
  const permissions = new Map();
  const chatThreads = { design: new Map(), code: new Map() };
  const summarizeChat = (thread) => {
    const last = thread.turns.at(-1);
    const previewSrc = last?.request?.trim() || last?.response || "";
    const targetName = [...thread.turns].reverse().find((t) => t.target?.name)?.target?.name ?? null;
    return {
      id: thread.id,
      mode: thread.mode,
      title: thread.title || "Nova conversa",
      createdAt: thread.createdAt,
      updatedAt: thread.updatedAt,
      turnCount: thread.turns.length,
      lastPreview: previewSrc.replace(/\s+/g, " ").trim().slice(0, 120),
      targetName,
      taskKind: thread.mode === "code" ? (thread.taskKind ?? null) : null,
    };
  };
  window.seedChatHistory = (threads) => {
    for (const thread of threads) {
      const bucket = chatThreads[thread.mode];
      if (bucket) bucket.set(thread.id, structuredClone(thread));
    }
  };
  let browser;
  let devServer = {
    repoPath: path, status: "stopped", external: false, activeTargetId: null, url: null, port: null, error: null, candidates: [], plan: null, logs: [],
  };
  let workbenchPreview = {
    repoPath: path, status: "stopped", baseUrl: null, port: null, token: null, error: null, unsupportedReason: null, plan: null, logs: [],
  };
  const offerVite = (target) => {
    if (!target?.trusted || target.framework !== "vite" || !window.viteInstances?.length) return false;
    devServer = {
      repoPath: devServer.repoPath, status: "available", external: false, activeTargetId: target.id,
      url: null, port: null, error: null, candidates: structuredClone(window.viteInstances), logs: [],
    };
    return true;
  };
  // What the backend writes and approves when it creates a project.
  const blankDocument = (folder) => {
    const node = (id, nodeType, name, children) => ({
      docId: "telas", id, nodeType, name, width: 1440, height: 900, x: 0, y: 0, rotation: 0, opacity: 1, visible: true,
      fills: [], strokes: [], effects: [], children, boundVariables: {}, variantProperties: {},
    });
    return {
      id: "telas", name: "Telas.fig", filePath: `${folder}/Telas.fig`, role: "screen", images: {}, components: [],
      variableCollections: [], variables: [], nodeCount: 2,
      pages: [node("1:0", "CANVAS", "Telas", [node("1:1", "FRAME", "Tela", [])])],
    };
  };
  const createdPlan = (folder) => ({
    repoPath: folder, recommendedId: "root:dev", warnings: [],
    targets: [{
      id: "root:dev", name: "dev", framework: "vite", frameworkLabel: "Vite", packageManager: "npm",
      scriptName: "dev", scriptCommand: "vite", lifecycleCommands: [], displayCommand: "npm run dev",
      cwdRelative: "", defaultPort: 5173, revision: "script-1", trusted: true, dependenciesInstalled: false,
      portBlocked: false,
      install: {
        state: "missing", packages: [], displayCommand: "npm ci --no-workspaces --no-audit --no-fund --ignore-scripts",
        trusted: true, created: true, revision: "install-1",
      },
    }],
  });
  // Specs that are not about the install may leave it out of their plan.
  const devServerSnapshot = () => {
    for (const target of window.devServerPlan?.targets ?? []) {
      target.lifecycleCommands ??= [];
      target.install ??= {
        state: "ready", packages: [], displayCommand: `${target.packageManager} install`,
        trusted: true, created: false, revision: "install-1",
      };
    }
    return structuredClone({ suggestInstall: false, installFinished: false, ...devServer, plan: planBeforeInstall ?? window.devServerPlan ?? null });
  };
  // One step for each install: "success" (also when there is none), "wait" (until
  // `finishInstall`), { error } or { incomplete: true }, which ends well with libraries still
  // missing.
  window.installSteps = [];
  window.runRefusals = [];
  let pendingInstall = null;
  // As in the backend, the plan read before an install is the one shown until something reads the
  // files again: the end of the install, a new start or `dev_server_state`. Stopping does not.
  let planBeforeInstall = null;
  let codeTurn = false;
  let cancelTurn = () => {};
  const finishInstall = (step = "success") => {
    const install = pendingInstall;
    if (!install || step === "wait") return;
    pendingInstall = null;
    planBeforeInstall = null;
    const log = (stream, text) => ({ id: devServer.logs.length + 1, stream, text });
    if (step.error) {
      devServer = { ...devServer, status: "error", error: step.error, logs: [...devServer.logs, log("system", step.error)] };
      emitDevServer();
      return;
    }
    const target = window.devServerPlan.targets.find(t => t.id === install.targetId);
    if (!step.incomplete) target.install = { ...target.install, state: "ready", packages: [] };
    devServer = { ...devServer, logs: [...devServer.logs, log("stdout", "added 1 package")] };
    if (install.thenStart) return startInstalled(target);
    devServer = {
      ...devServer, status: "stopped", activeTargetId: null, installFinished: true,
      logs: [...devServer.logs, log("system", "Dependências instaladas.")],
    };
    emitDevServer();
  };
  window.finishInstall = finishInstall;
  // As with npm, pnpm and Yarn 1, the files already read as ready while a script of the project
  // still runs. A cancellation from here on leaves them so.
  window.finishPackages = () => {
    const target = window.devServerPlan.targets.find(t => t.id === pendingInstall.targetId);
    target.install = { ...target.install, state: "ready", packages: [] };
  };
  const startInstalled = (target, keepLogs = true) => {
    planBeforeInstall = null;
    const starting = !!window.devServerStayStarting;
    const port = target.defaultPort ?? 5173;
    const url = window.devServerUrl ?? `http://localhost:${port}/`;
    const logs = keepLogs ? devServer.logs : [];
    devServer = {
      repoPath: devServer.repoPath, external: false, activeTargetId: target.id, error: null, candidates: [],
      status: starting ? "starting" : "running", url: starting ? null : url, port: starting ? null : port,
      logs: [...logs, {
        id: logs.length + 1, stream: "system",
        text: `Iniciando ${target.frameworkLabel} com \`${target.displayCommand}\`…`,
      }],
    };
    return emitDevServer();
  };
  const authorizeRun = (target, absent, args) => {
    if (args.revision !== target.revision || args.installRevision !== target.install.revision) {
      throw new Error("Invalid input: A configuração do projeto mudou. Revise os comandos novamente antes de rodar.");
    }
    if (args.approve) {
      target.trusted = true;
      target.install.trusted = true;
    } else if (!target.trusted || ((absent || args.forceInstall) && !target.install.trusted)) {
      throw new Error("Invalid input: Confirme a execução do projeto antes de continuar.");
    }
  };
  const startInstall = (target, thenStart) => {
    planBeforeInstall = structuredClone(window.devServerPlan);
    // As in the backend, an install that began and did not finish leaves nothing usable.
    target.install = { ...target.install, state: "missing", packages: [] };
    devServer = {
      repoPath: devServer.repoPath, status: "installing", external: false, activeTargetId: target.id,
      url: null, port: null, error: null, candidates: [],
      logs: [{ id: 1, stream: "system", text: `Instalando dependências com \`${target.install.displayCommand}\`…` }],
    };
    const install = { targetId: target.id, thenStart };
    pendingInstall = install;
    const step = window.installSteps.shift();
    // The command answers before the install ends. Stopping it in between drops the step.
    setTimeout(() => { if (pendingInstall === install) finishInstall(step); });
    return emitDevServer();
  };
  const emitDevServer = () => {
    const snap = devServerSnapshot();
    listeners.get("dev-server:updated")?.({ payload: snap });
    return snap;
  };
  const stopServer = () => {
    pendingInstall = null;
    devServer = {
      ...devServer,
      status: "stopped",
      external: false,
      activeTargetId: null,
      url: null,
      port: null,
      error: null,
      suggestInstall: false,
      installFinished: false,
      candidates: [],
      logs: [...devServer.logs, { id: devServer.logs.length + 1, stream: "system", text: devServer.external ? "Desconectado." : "Servidor local encerrado." }],
    };
    return emitDevServer();
  };
  // Another repository ends the server, which is announced for the previous one, and is itself
  // announced before its plan is read. Specs that switch projects list one plan for each path in
  // `devServerPlans`.
  const openRepository = (repoPath) => {
    if (!repoPath || repoPath === devServer.repoPath) return;
    stopServer();
    planBeforeInstall = null;
    devServer = {
      repoPath, status: "stopped", external: false, activeTargetId: null, url: null, port: null, error: null, candidates: [], logs: [],
    };
    window.devServerPlan = window.devServerPlans?.[repoPath] ?? null;
    listeners.get("dev-server:updated")?.({ payload: structuredClone({ suggestInstall: false, installFinished: false, ...devServer, plan: null }) });
  };
  const emitWorkbenchPreview = () => {
    const snap = structuredClone({
      ...workbenchPreview,
      plan: window.workbenchPreviewPlan ?? null,
      unsupportedReason: window.workbenchPreviewUnsupported ?? null,
    });
    listeners.get("workbench-preview:updated")?.({ payload: snap });
    return snap;
  };
  window.emitDevServerUpdate = (patch) => {
    if (patch.status) planBeforeInstall = null;
    devServer = { ...devServer, ...(patch.status && { installFinished: false }), ...patch };
    return emitDevServer();
  };
  window.emitWorkbenchPreviewUpdate = (patch) => {
    workbenchPreview = { ...workbenchPreview, ...patch };
    return emitWorkbenchPreview();
  };
  const history = [];
  let index = 0;
  function frame() {
    return {
      diagnostics: window.previewDiagnostics ?? [],
      url: history[index], width: browser.width, height: browser.height,
      canBack: index > 0, canForward: index < history.length - 1,
      image: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=",
    };
  }
  function session(mode, connected = false) {
    const isMock = !!workspace.acpConfig.useMockAgent;
    const defaultModel = "modelo-" + mode;
    const currentModel = workspace.acpConfig.model || defaultModel;
    const modelChoices = [
      { value: defaultModel, name: defaultModel, group: null, description: null, supportsImages: null },
      { value: "modelo-pro", name: "Modelo Pro", group: null, description: null, supportsImages: null },
    ];
    if (!modelChoices.some((choice) => choice.value === currentModel)) {
      modelChoices.push({ value: currentModel, name: currentModel, group: null, description: null, supportsImages: null });
    }
    return {
      connected, sessionId: connected ? mode : null,
      agentName: agentNameFor(workspace.acpConfig), agentVersion: "1.0.0", protocolVersion: 1,
      isMock, cwd: path, designMcps: [],
      mcpLive: connected && !window.mcpDown, mcpAttached: connected && workspace.acpConfig.attachMcpServer !== false,
      devtoolsAttached: connected && mode === "code" && !isMock && !!browser?.share,
      details: {
        options: connected ? [
          {
            id: "model", name: "Modelo", category: "model", current: currentModel,
            optionType: "select", choices: modelChoices,
          },
          modeOptionFor(workspace.acpConfig),
          {
            id: "effort", name: "Esforço", category: "thought_level", current: "medium",
            optionType: "select",
            choices: [
              { value: "low", name: "Baixo", group: null, description: null, supportsImages: null },
              { value: "medium", name: "Médio", group: null, description: null, supportsImages: null },
              { value: "high", name: "Alto", group: null, description: null, supportsImages: null },
            ],
          },
          {
            id: "fast", name: "Modo rápido", category: "fast", current: "false",
            optionType: "boolean", choices: [],
          },
        ] : [],
        commands: null, plugins: null, usage: null, capabilities: [], mcpTools: [],
      },
    };
  }

  window.prompts = [];
  window.shadcnRequests = [];
  window.shadcnProject = {
    package: "shadcn@4.24.1", initCommand: "npx shadcn@4.24.1 init --yes", buildCommand: "npx shadcn@4.24.1 build",
    initBlocked: null, registry: null,
  };
  window.designToolkit = {
    customized: false, installer: "skills@1.12.2",
    skills: ["shadcn", "outra-skill"].map((id) => ({
      id, summary: `Skill ${id}`, source: "example/repo", commit: "0123456789", docs: "https://example.org/docs",
      audit: "https://example.org/audit", warning: id === "shadcn" ? "Alerta de auditoria" : null,
      active: id === "shadcn", installed: "no",
    })),
    servers: [["shadcn", "shadcn@4.24.1"], ["outro-mcp", "outro-mcp@1.0.0"]].map(([id, pkg]) => ({
      id, package: pkg, summary: `MCP ${id}`, docs: "https://example.org/docs", warning: null, active: id === "shadcn",
    })),
  };
  window.permissionRequests = [];
  window.permissionResponses = [];
  window.savedConfigs = [];
  window.configOptionRequests = [];
  window.designSystemRequests = [];
  // Imports of each profile that the open project lacks.
  window.missingImports = {};
  window.importChecks = [];
  window.browserRequests = [];
  window.environmentRequests = [];
  window.openedPages = [];
  window.disconnections = [];
  window.browserActions = [];
  window.reportedVisualIssues = [];
  window.fastRefreshRequests = [];
  window.devServerRequests = [];
  window.workbenchPreviewRequests = [];
  window.undoRedoRequests = [];
  const tokenHistoryByDoc = new Map();
  const formatMockTokenValue = (valueType, value) => {
    if (valueType === "FLOAT") return `${value}px`;
    if (valueType === "BOOLEAN") return String(Boolean(value));
    return String(value);
  };
  const resolveMockColor = (tokens, docId, mode, formula) => {
    const channels = (id) => {
      const source = tokens.find((item) => item.sourceDocId === docId && item.id === id);
      const hex = source.modeValues[mode] ?? source.value;
      const [r, g, b, a = 255] = hex.slice(1).match(/../g).map((part) => parseInt(part, 16));
      return [r, g, b, a];
    };
    const color = channels(formula.base);
    if (formula.kind === "alpha") color[3] = 255 * formula.percent / 100;
    if (formula.kind === "mix") {
      const other = channels(formula.other);
      color.forEach((channel, i) => { color[i] += (other[i] - channel) * formula.percent / 100; });
    }
    if (color[3] === 255) color.pop();
    return "#" + color.map((channel) => Math.round(channel).toString(16).padStart(2, "0")).join("").toUpperCase();
  };
  const rebuildMockBundleExports = (bundle) => {
    const cssLines = (bundle.tokens ?? []).map((t) => `  ${t.cssVar}: ${t.value};`);
    bundle.cssVariables = `:root {\n${cssLines.join("\n")}\n}`;
    bundle.tailwindTheme = `@theme {\n${cssLines.join("\n")}\n}`;
    bundle.shadcnCss = `:root {\n${cssLines.join("\n")}\n}\n\n@theme inline {\n${cssLines.join("\n")}\n}`;
  };
  const syncDocHistoryStatus = (docId) => {
    const stack = tokenHistoryByDoc.get(docId) ?? { undo: [], redo: [] };
    workspace.history = {
      ...workspace.history,
      [docId]: {
        canUndo: stack.undo.length > 0,
        canRedo: stack.redo.length > 0,
        undoLabel: stack.undo.at(-1)?.label ?? null,
        redoLabel: stack.redo.at(-1)?.label ?? null,
        undoCount: stack.undo.length,
        redoCount: stack.redo.length,
        dirty: stack.undo.length > 0,
        lastAiNodeIds: [],
      },
    };
    return workspace.history[docId];
  };
  window.chatHistoryRequests = [];
  window.tokenConfigRequests = [];
  window.writtenGeneratedFiles = [];
  window.frameFailures = 0;
  window.unexpectedCommands = [];
  window.editorRequests = [];
  window.confirmRequests = [];
  window.confirmAnswer = false;
  window.removedDocuments = [];
  window.openedFiles = [];
  window.windowDestroyed = false;
  /** What the native side does when the person closes the window. */
  window.requestClose = () => listeners.has("tauri://close-requested")
    ? listeners.get("tauri://close-requested")({ event: "tauri://close-requested", id: 0, payload: null })
    : (window.windowDestroyed = true);
  window.emitCatalogUpdate = (changes) => {
    const { activeDesignSystemId, componentCatalog, detectedShadcn } = workspace;
    const payload = { targetRepoPath: repoPath, activeDesignSystemId, componentCatalog, detectedShadcn, ...changes };
    if (payload.targetRepoPath === repoPath && payload.activeDesignSystemId === activeDesignSystemId) {
      workspace.componentCatalog = payload.componentCatalog;
      workspace.detectedShadcn = payload.detectedShadcn;
    }
    listeners.get("catalog:updated")?.({ payload: structuredClone(payload) });
  };
  window.exportedAssets = [];
  window.inspectedPoints = [];
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener: (name) => listeners.delete(name),
  };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
    transformCallback: (callback) => callback,
    async invoke(command, args) {
      const { mode, relativePath } = args;
      switch (command) {
        case "plugin:event|listen":
          listeners.set(args.event, args.handler);
          return listeners.size;
        case "plugin:app|set_app_theme":
        case "plugin:event|unlisten": return;
        case "plugin:opener|open_url":
          window.openedPages.push(args.url);
          return;
        case "plugin:dialog|open": return window.dialogPath ?? path;
        case "plugin:dialog|save": return `${path}/saida`;
        case "save_fig_file": {
          const documents = window.prototypeDocument ? [window.prototypeDocument] : workspace.documents;
          const doc = documents.find((item) => item.id === args.docId);
          if (!doc || !args.path) throw new Error("Missing document or destination");
          doc.filePath = args.path;
          return structuredClone({
            result: { path: args.path, bytesWritten: 1024, roundtripPreserved: false },
            workspace: { ...workspace, documents, targetRepoPath: repoPath },
            warning: window.saveBaselineWarning ?? null,
          });
        }
        case "list_swap_options": return [];
        case "export_asset_file":
          window.exportedAssets.push(args);
          return { path: args.path, format: args.format, bytesWritten: args.payload.length };
        case "get_workspace_state":
          return { ...workspace, detectedAgents: currentDetectedAgents(), targetRepoPath: null };
        case "start_project": {
          const { kind, path: folder, parent, name, profileId } = args.request;
          const creating = kind === "create";
          (window.projectRequests ??= []).push(structuredClone(args.request));
          if (creating) {
            args.onStep.onmessage(window.creationStep ?? "reading");
            await window.creationGate;
          }
          repoPath = creating ? `${parent}/${name}` : folder;
          Object.assign(workspace, { documents: [], history: {} }, creating
            ? { documents: [blankDocument(repoPath)], activeDesignSystemId: profileId } : window.projectDocuments);
          if (creating) (window.devServerPlans ??= {})[repoPath] ??= createdPlan(repoPath);
          openRepository(repoPath);
          return structuredClone({ ...workspace, detectedAgents: currentDetectedAgents(), targetRepoPath: repoPath });
        }
        case "code_experiment_status": {
          const reviewFailure = args.review && window.experimentReviewError
            ? { reason: window.experimentReviewError, discardToken: "discard-only" } : null;
          return { available: !!window.gitEnabled, active: !!window.experiment, resume: !!window.resumeExperiment,
            files: args.review && !reviewFailure ? window.experimentFiles ?? [] : [],
            revision: args.review && !reviewFailure ? "reviewed" : null, reviewFailure };
        }
        case "switch_code_experiment": {
          const recovery = args.action === "discardWithoutReview";
          if (!args.confirmed || (args.action !== "start" && (recovery !== !!window.experimentReviewError
            || args.revision !== (recovery ? "discard-only" : "reviewed")))) break;
          if (args.action === "start" && window.resumeExperiment && window.experimentReviewError) {
            throw window.experimentReviewError;
          }
          if (args.fromOrigin) {
            if (!window.resumeExperiment || !["discard", "discardWithoutReview"].includes(args.action)) break;
            (window.experimentActions ??= []).push(args.action);
            window.resumeExperiment = false;
            return { workspace: structuredClone({ ...workspace, targetRepoPath: repoPath }), warning: null };
          }
          if (args.action !== "start" && !window.experiment) break;
          (window.experimentActions ??= []).push(args.action);
          window.resumeExperiment = false;
          window.experiment = args.action === "start";
          repoPath = window.experiment ? "/experiments/checkout" : path;
          sessions.clear();
          browser = undefined;
          openRepository(repoPath);
          return { workspace: structuredClone({ ...workspace, targetRepoPath: repoPath }), warning: null };
        }
        case "restore_code_checkpoint":
          if (!args.confirmed || args.id !== window.checkpoint?.id) break;
          window.restoredCheckpoint = args.id;
          return;
        case "preview_fig_file":
          if (window.figPreviewError) throw window.figPreviewError;
          return window.figPreview ?? { bytes: 1_500_000, images: 0, thumbnail: null };
        case "plan_design_start":
          (window.designStartRequests ??= []).push({ command, ...structuredClone(args) });
          if (window.designPlanError) throw window.designPlanError;
          return window.designPlan ?? null;
        case "apply_design_start": {
          (window.designStartRequests ??= []).push({ command, ...structuredClone(args) });
          if (window.designStartError) throw window.designStartError;
          const wanted = new Set(args.screens.map(({ nodeId }) => nodeId));
          return {
            workspace: structuredClone({ ...workspace, detectedAgents: currentDetectedAgents(), targetRepoPath: repoPath }),
            screens: window.designPlan.screens.filter(({ nodeId }) => wanted.has(nodeId)),
          };
        }
        case "set_target_repository":
          repoPath = args.repoPath;
          openRepository(repoPath);
          return { ...workspace, detectedAgents: currentDetectedAgents(), targetRepoPath: repoPath };
        case "plugin:dialog|message": {
          window.confirmRequests.push({ title: args.title, message: args.message });
          return args.buttons.OkCancelCustom[window.confirmAnswer ? 0 : 1];
        }
        case "plugin:window|destroy":
          window.windowDestroyed = true;
          return;
        case "upsert_code_connect": {
          const { entries } = workspace.codeConnect;
          const saved = { ...structuredClone(args.entry), id: args.entry.id || `entry-${entries.length + 1}` };
          const index = entries.findIndex((entry) => entry.id === saved.id);
          entries.splice(index < 0 ? entries.length : index, index < 0 ? 0 : 1, saved);
          return [{ ...structuredClone(workspace), targetRepoPath: repoPath }, saved];
        }
        case "remove_fig_document":
          window.removedDocuments.push(args.docId);
          workspace.documents = workspace.documents.filter((doc) => doc.id !== args.docId);
          return { ...workspace, targetRepoPath: repoPath };
        case "instantiate_component": {
          (window.instantiateComponentRequests ??= []).push(args);
          const targetDoc = workspace.documents.find((d) => d.id === args.targetDocId);
          const find = (nodes, id) =>
            nodes.reduce((hit, n) => hit ?? (n.id === id ? n : find(n.children ?? [], id)), null);
          const parent = targetDoc ? find(targetDoc.pages ?? [], args.parentId) : null;
          const setInfo = (workspace.componentSets ?? []).find(
            (cs) =>
              cs.docId === args.symbolDocId &&
              (cs.setId === args.symbolNodeId ||
                cs.variants.some((v) => v.symbolId === args.symbolNodeId))
          );
          const variant =
            setInfo?.variants.find((v) => v.symbolId === args.symbolNodeId) ??
            setInfo?.variants[0];
          if (parent && setInfo && variant) {
            const newId = `inst:${(parent.children ?? []).length + 1}`;
            const defaults = Object.fromEntries(
              (setInfo.propDefs ?? [])
                .filter((d) => d.propType !== "VARIANT")
                .map((d) => [d.name, d.defaultValue])
            );
            parent.children.push({
              id: newId,
              docId: targetDoc.id,
              name: setInfo.setName,
              nodeType: "INSTANCE",
              visible: true,
              opacity: 1,
              x: args.x ?? 48,
              y: args.y ?? 48,
              width: 120,
              height: 36,
              cornerRadius: 8,
              cornerRadii: null,
              fills: [{ paintType: "SOLID", visible: true, opacity: 1, color: { r: 0.98, g: 0.98, b: 0.98, a: 1 }, imageHash: null, boundVariable: "color/primary" }],
              strokes: [],
              strokeWeight: 0,
              effects: [],
              autoLayout: null,
              text: null,
              componentKey: variant.componentKey,
              isComponentSet: false,
              instanceRef: {
                symbolId: variant.symbolId,
                componentKey: variant.componentKey,
                componentName: setInfo.setName,
                resolution: "cross_file_ds",
                sourceDocId: setInfo.docId,
                overrides: {},
                componentPropValues: defaults,
              },
              boundVariables: { fill: "color/primary" },
              variantProperties: { ...variant.properties },
              children: [],
            });
          }
          return structuredClone({ ...workspace, targetRepoPath: repoPath });
        }
        case "switch_variant": {
          (window.switchVariantRequests ??= []).push(args);
          const doc = workspace.documents.find((d) => d.id === args.docId);
          const visit = (node) => {
            if (node.id === args.nodeId) {
              node.variantProperties = { ...(node.variantProperties ?? {}), ...args.variantProps };
              return true;
            }
            return (node.children ?? []).some(visit);
          };
          for (const page of doc?.pages ?? []) visit(page);
          return structuredClone({ ...workspace, targetRepoPath: repoPath });
        }
        case "apply_collection_mode": {
          (window.collectionModeRequests ??= []).push(args);
          const visit = (node) => {
            if (node.id === args.nodeId) {
              node.activeModes = { ...(node.activeModes ?? {}), [args.collectionId]: args.modeId };
              node.activeModeId = args.modeId;
              return true;
            }
            return (node.children ?? []).some(visit);
          };
          const doc = workspace.documents.find((d) => d.id === args.docId);
          for (const page of doc?.pages ?? []) visit(page);
          return structuredClone({ ...workspace, targetRepoPath: repoPath });
        }
        case "set_instance_property": {
          (window.instancePropertyRequests ??= []).push(args);
          const visit = (node) => {
            if (node.id === args.nodeId) {
              if (node.instanceRef) {
                node.instanceRef.componentPropValues = {
                  ...(node.instanceRef.componentPropValues ?? {}),
                  [args.propName]: args.value,
                };
              }
              return true;
            }
            return (node.children ?? []).some(visit);
          };
          const doc = workspace.documents.find((d) => d.id === args.docId);
          for (const page of doc?.pages ?? []) visit(page);
          return structuredClone({ ...workspace, targetRepoPath: repoPath });
        }
        case "attach_shadcn_library": {
          (window.attachShadcnLibraryCalls ??= []).push(true);
          if (window.attachedShadcnLibrary) Object.assign(workspace, window.attachedShadcnLibrary);
          return structuredClone({ ...workspace, targetRepoPath: repoPath });
        }
        case "preview_shadcn_theme": {
          (window.previewShadcnThemeRequests ??= []).push(args.input);
          if (typeof window.mockThemePreview === "function") {
            return window.mockThemePreview(args.input);
          }
          const hasLowContrast = Boolean(args.input?.css?.includes("#777777"));
          return {
            style: args.input?.style ?? "Vega",
            iconLibrary: args.input?.iconLibrary ?? "lucide",
            base: args.input?.base ?? "radix",
            radius: args.input?.style?.toLowerCase() === "lyra" ? "0rem" : (args.input?.radius ?? "0.5rem"),
            lightTokens: { "--background": "#FFFFFF", "--foreground": "#09090B", "--primary": "#18181B", "--primary-foreground": "#FAFAFA", "--card": "#FFFFFF", "--border": "#E4E4E7" },
            darkTokens: { "--background": "#09090B", "--foreground": "#FAFAFA", "--primary": "#FAFAFA", "--primary-foreground": "#18181B", "--card": "#18181B", "--border": "#27272A" },
            styleTokens: { "--font-sans": args.input?.font, "--shadow-md": args.input?.shadow ? "0 6px 18px rgb(0 0 0 / 18%)" : "none" },
            changes: hasLowContrast ? [{ mode: "Light", token: "--foreground", before: "#09090B", after: "#777777" }] : [],
            contrastWarnings: hasLowContrast
              ? ["Modo Light: contraste insuficiente entre --foreground e --background (1.9:1, recomendado >= 4.5:1)."]
              : [],
            baseMismatchWarning: args.input?.base === "base" && workspace.detectedShadcn?.base === "radix"
              ? "O projeto usa Radix UI (`radix-ui`), mas o preset selecionado usa Base UI (`base`)."
              : null,
            ignoredTokens: [],
          };
        }
        case "apply_shadcn_theme": {
          (window.applyShadcnThemeRequests ??= []).push(args.input);
          const preview = {
            style: args.input?.style ?? "Vega",
            iconLibrary: args.input?.iconLibrary ?? "lucide",
            base: args.input?.base ?? "radix",
            radius: args.input?.radius ?? "0.5rem",
            lightTokens: { "--background": "#FFFFFF", "--foreground": "#09090B", "--primary": "#18181B", "--primary-foreground": "#FAFAFA" },
            darkTokens: { "--background": "#09090B", "--foreground": "#FAFAFA", "--primary": "#FAFAFA", "--primary-foreground": "#18181B" },
            contrastWarnings: [],
            baseMismatchWarning: null,
            ignoredTokens: [],
          };
          return {
            workspace: structuredClone({ ...workspace, targetRepoPath: repoPath }),
            preview,
            syncedFiles: args.input?.syncToCode ? ["src/styles/theme.css", "index.html", "components.json"] : [],
          };
        }
        case "open_fig_file":
          window.openedFiles.push(args.path);
          return { ...workspace, targetRepoPath: repoPath };
        case "set_active_design_system":
          workspace.activeDesignSystemId = args.profileId;
          return { ...workspace, targetRepoPath: repoPath };
        case "unresolved_profile_imports":
          window.importChecks.push(args.profileId);
          if (window.importCheckError) throw new Error(window.importCheckError);
          if (!workspace.designSystems.some((ds) => ds.id === args.profileId)) {
            throw new Error("Invalid input: Escolha um Design System disponível.");
          }
          // As in the backend, only projects that Figmify created are checked.
          return window.devServerPlan?.targets.some(({ install }) => install?.created)
            ? structuredClone(window.missingImports[args.profileId] ?? []) : [];
        case "create_design_system": {
          window.designSystemRequests.push({ command, input: args.input });
          const { cloneFromId, packageScope } = args.input;
          const source = workspace.designSystems.find((ds) => ds.id === cloneFromId);
          if (cloneFromId && !source) throw new Error(`Not found: Design System '${cloneFromId}' not found`);
          // As in the backend, a copy keeps the components and the links, under its own scope.
          const oldScope = source?.packageScope.replace(/\/+$/, "");
          const newScope = packageScope.trim().replace(/\/+$/, "");
          const rebased = (item) => {
            const inside = oldScope && newScope && (item.importPath + "/").startsWith(oldScope + "/");
            return { ...item, importPath: inside ? newScope + item.importPath.slice(oldScope.length) : item.importPath };
          };
          const profile = {
            ...args.input, id: "custom-ui", framework: "react", isBuiltin: false,
            referenceTokens: structuredClone(source?.referenceTokens ?? []),
            tokenConfig: structuredClone(source?.tokenConfig ?? defaultTokenConfig),
            catalogComponents: (source?.catalogComponents ?? [])
              .map((item, index) => ({ ...rebased(item), id: `custom-ui-component-${index}` })),
            codeConnect: {
              ...(source?.codeConnect ?? codeConnect), styling: args.input.styling,
              entries: (source?.codeConnect.entries ?? []).map(rebased),
            },
          };
          workspace.designSystems = [...workspace.designSystems, profile];
          workspace.activeDesignSystemId = profile.id;
          workspace.codeConnect = profile.codeConnect;
          return { ...workspace, targetRepoPath: repoPath };
        }
        case "delete_design_system": {
          window.designSystemRequests.push({ command, id: args.profileId });
          workspace.designSystems = workspace.designSystems.filter((ds) => ds.id !== args.profileId);
          if (workspace.activeDesignSystemId === args.profileId) {
            workspace.activeDesignSystemId = workspace.designSystems[0].id;
          }
          return { ...workspace, targetRepoPath: repoPath };
        }
        case "add_ds_component": {
          const id = workspace.activeDesignSystemId;
          window.designSystemRequests.push({ command, id, component: args.component });
          const active = workspace.designSystems.find((ds) => ds.id === id);
          const catalogComponents = [...active.catalogComponents, args.component];
          workspace.designSystems = workspace.designSystems.map((ds) =>
            ds.id === id ? { ...ds, catalogComponents } : ds
          );
          workspace.componentCatalog = { ...workspace.componentCatalog, localComponents: catalogComponents };
          return { ...workspace, targetRepoPath: repoPath };
        }
        case "dispatch_editor_ops": {
          window.editorRequests.push(args.req);
          if (args.req.ops.every((op) => op.op === "update_document_variables")) {
            const docId = args.req.docId;
            const bundle = window.mockTokensBundle;
            if (bundle) {
              const stack = tokenHistoryByDoc.get(docId) ?? { undo: [], redo: [] };
              const before = structuredClone(bundle);
              const doc = workspace.documents.find((item) => item.id === docId);
              const beforeVariables = structuredClone(doc?.variables);
              for (const op of args.req.ops) {
                for (const upd of op.updates ?? []) {
                  const tok = (bundle.tokens ?? []).find(
                    (t) =>
                      t.name.toLowerCase() === upd.variableName.toLowerCase() &&
                      (!t.sourceDocId || t.sourceDocId === docId)
                  );
                  if (!tok) continue;
                  tok.modeValues = { ...(tok.modeValues ?? {}) };
                  for (const [modeKey, rawVal] of Object.entries(upd.modeValues ?? {})) {
                    const formatted = rawVal?.formula ? resolveMockColor(bundle.tokens, docId, modeKey, rawVal.formula)
                      : formatMockTokenValue(upd.valueType, rawVal);
                    const variable = doc?.variables?.find((item) => item.id === tok.id);
                    if (variable) {
                      const group = doc.variableCollections.find((item) => item.id === variable.collectionId);
                      const modeId = group?.modes.find((item) => item.name === modeKey)?.modeId ?? modeKey;
                      variable.colorFormulas ??= {};
                      if (rawVal?.formula) variable.colorFormulas[modeId] = structuredClone(rawVal.formula);
                      else delete variable.colorFormulas[modeId];
                      variable.modeValues[modeId] = formatted;
                    }
                    if (modeKey === "default") {
                      tok.value = formatted;
                      const firstMode = Object.keys(tok.modeValues)[0];
                      if (firstMode) tok.modeValues[firstMode] = formatted;
                    } else {
                      tok.modeValues[modeKey] = formatted;
                      const firstMode = Object.keys(tok.modeValues)[0];
                      if (!firstMode || firstMode === modeKey) tok.value = formatted;
                    }
                  }
                  tok.aliasOf = null;
                }
              }
              rebuildMockBundleExports(bundle);
              stack.undo.push({ label: args.req.label, before, after: structuredClone(bundle), beforeVariables, afterVariables: structuredClone(doc?.variables) });
              stack.redo = [];
              tokenHistoryByDoc.set(docId, stack);
            }
            const historyStatus = syncDocHistoryStatus(docId);
            return {
              workspace: structuredClone({ ...workspace, targetRepoPath: repoPath }),
              transaction: {
                outcome: { createdNodeIds: [], mutatedNodeIds: [], deletedNodeIds: [], primarySelectedId: null },
                history: historyStatus,
              },
            };
          }
          const doc = window.prototypeDocument;
          if (!doc) break;
          const find = (nodes, id) => nodes.reduce((hit, node) => hit ?? (node.id === id ? node : find(node.children, id)), null);
          const createdNodeIds = [];
          for (const op of args.req.ops) {
            if (op.op === "update_node") {
              const { clearFlowStart, ...patch } = op.patch;
              const node = find(doc.pages, op.nodeId);
              Object.assign(node, patch, clearFlowStart ? { flowStart: null } : {});
              node.interactions = node.interactions?.map((link, index) => ({ ...link, id: link.id || `${node.id}-${index}` }));
            } else if (op.op === "duplicate_nodes" || op.op === "create_node") {
              const source = op.op === "create_node"
                ? { ...doc.pages[0].children[0], ...op.spec, flowStart: null, interactions: [], children: [] }
                : { ...find(doc.pages, op.nodeIds[0]), flowStart: null };
              const copy = { ...structuredClone(source), id: `new:${doc.pages[0].children.length}`, x: source.x + (op.offsetX ?? 0) };
              if (op.op === "duplicate_nodes") copy.name += " Copy";
              doc.pages[0].children.push(copy);
              createdNodeIds.push(copy.id);
            } else throw new Error("Operação não simulada: " + op.op);
          }
          return {
            workspace: { ...workspace, targetRepoPath: path, documents: [structuredClone(doc)] },
            transaction: { outcome: { createdNodeIds, mutatedNodeIds: [], deletedNodeIds: [], primarySelectedId: createdNodeIds[0] ?? args.req.ops[0].nodeId } },
          };
        }
        case "undo_document_edit": {
          window.undoRedoRequests.push({ command, docId: args.docId });
          const stack = tokenHistoryByDoc.get(args.docId);
          if (stack?.undo.length) {
            const entry = stack.undo.pop();
            stack.redo.push(entry);
            window.mockTokensBundle = structuredClone(entry.before);
            const doc = workspace.documents.find((item) => item.id === args.docId);
            if (doc && entry.beforeVariables) doc.variables = structuredClone(entry.beforeVariables);
          }
          syncDocHistoryStatus(args.docId);
          return structuredClone({ ...workspace, targetRepoPath: repoPath });
        }
        case "redo_document_edit": {
          window.undoRedoRequests.push({ command, docId: args.docId });
          const stack = tokenHistoryByDoc.get(args.docId);
          if (stack?.redo.length) {
            const entry = stack.redo.pop();
            stack.undo.push(entry);
            window.mockTokensBundle = structuredClone(entry.after);
            const doc = workspace.documents.find((item) => item.id === args.docId);
            if (doc && entry.afterVariables) doc.variables = structuredClone(entry.afterVariables);
          }
          syncDocHistoryStatus(args.docId);
          return structuredClone({ ...workspace, targetRepoPath: repoPath });
        }
        case "create_new_document": {
          if (window.prototypeDocument) {
            return { ...workspace, targetRepoPath: path, documents: [structuredClone(window.prototypeDocument)] };
          }
          const frame = {
            docId: "design", id: "1:1", nodeType: "FRAME", name: "Checkout",
            width: 1040, height: 720, x: 0, y: 0, rotation: 0, opacity: 1, visible: true,
            fills: [], strokes: [], effects: [], children: [], boundVariables: {}, variantProperties: {},
          };
          if (window.nestedStrokes) {
            const solid = (r, g, b) => [{
              paintType: "SOLID", color: { r, g, b, a: 1 }, opacity: 1, visible: true,
            }];
            const child = {
              ...frame, id: "1:3", nodeType: "RECTANGLE", name: "Action",
              x: 20, y: 86, width: 180, height: 48, fills: solid(1, 0, 1),
            };
            const card = {
              ...frame, id: "1:2", name: "Card", x: 72, y: 40, width: 600, height: 320,
              fills: solid(0, 0, 1), strokes: solid(0, 0, 0), strokeWeight: 6, children: [child],
            };
            Object.assign(frame, {
              fills: solid(0, 1, 1), strokes: solid(0, 0, 0), strokeWeight: 4, children: [card],
            });
          }
          const section = { ...frame, id: "1:0", nodeType: "CANVAS", name: "Telas", children: [frame] };
          const doc = {
            id: frame.docId, name: args.name, role: args.role, pages: [section],
            images: {}, components: {}, variableCollections: [], variables: [], nodeCount: window.nestedStrokes ? 4 : 2,
          };
          window.setFrameImage = (image) => {
            const updated = structuredClone(doc);
            updated.pages[0].children[0].fills = [
              { paintType: "IMAGE", imageHash: "avatar", opacity: 1, visible: true },
            ];
            updated.images.avatar = image;
            listeners.get("workspace:updated")({ payload: { ...workspace, targetRepoPath: path, documents: [updated] } });
          };
          return { ...workspace, targetRepoPath: path, documents: [doc] };
        }
        case "mcp_activity": return { enabled: !!window.externalMcp, calls: window.mcpCalls ?? [] };
        case "set_external_mcp": window.externalMcp = args.enabled; return args.enabled;
        case "design_guide": return window.designGuide ?? null;
        case "lint_frame": return window.lintReports?.[args.preset] ?? { total: 0, findings: [] };
        case "get_frame_ir": return window.frameIr ?? {
          frameId: args.nodeId, frameName: "Checkout", usedImports: [], llmMarkdown: "# Checkout",
          root: { id: args.nodeId, children: [] },
          audit: { frameId: args.nodeId, frameName: "Checkout", totalNodes: 1, mappedInstances: 0, totalInstances: 0,
            coveragePercent: null, unmappedComponents: [], driftFindings: [],
            boundTokensCount: 0, hardcodedValuesCount: 0, unmappedInstances: 0 },
          sections: window.irSections?.[args.nodeId],
        };
        case "layout_canvas_text": {
          if (window.mockTextLayout) return window.mockTextLayout(args.boxes);
          const names = new Set(args.boxes.map(({ text }) => text.fontFamily));
          const families = [...names].map((family) => {
            const missing = ["Fonte Que Não Existe", "Outra Fonte Ausente"].includes(family);
            return { family, missing, resolved: missing ? "Inter" : family, bundled: missing };
          });
          return { families, layouts: [] };
        }
        case "set_missing_fonts":
          window.missingFonts = args.families;
          return null;
        case "list_templates":
        case "list_skills": return [];
        case "report_visual_issue":
          window.reportedVisualIssues.push(args.issue);
          return [];
        case "get_design_tokens": {
          const active = workspace.designSystems.find((ds) => ds.id === workspace.activeDesignSystemId);
          const mappings = active?.tokenConfig?.mappings ?? [];
          const base = window.mockTokensBundle ?? {
            tokens: [], observedTokens: [], dtcgJson: "{}", cssVariables: "", tailwindTheme: "", shadcnCss: ":root {\n  --background: #FFFFFF;\n}\n\n.dark {\n  --background: #09090B;\n}\n\n@theme inline {\n  --color-background: var(--background);\n}\n",
          };
          const enrichedTokens = (base.tokens ?? []).map((tok) => {
            const match = mappings.find(
              (m) => m.figmaTokenName.toLowerCase() === tok.name.toLowerCase()
            );
            return match
              ? { ...tok, mappedCodeToken: match.codeToken, usageHint: match.usageHint }
              : { ...tok, mappedCodeToken: null, usageHint: null };
          });
          return { shadcnCss: "", ...base, tokens: enrichedTokens, ...(args.everything ? window.mockEveryToken : null) };
        }
        case "plan_linked_styles":
          return Object.fromEntries(args.componentIds.flatMap((id) =>
            window.mockLinkedPlans?.[id] ? [[id, window.mockLinkedPlans[id]]] : []));
        case "apply_linked_styles":
          if (!window.testLinkedChanges || !args.inputs.length) throw new Error("Nenhum lote configurado.");
          return window.testLinkedChanges(args.inputs);
        case "plan_component_styles":
          return window.mockComponentStylePlan ?? { revision: "empty", filePath: "", tokens: [], metricTokens: {}, edits: [] };
        case "apply_component_style":
          if (!Array.isArray(args.input.edits) || !args.input.edits.length) throw new Error("Selecione uma correção.");
          if (!window.testStyleChange) throw new Error("Nenhum ajuste configurado.");
          return window.testStyleChange(args.input);
        case "undo_component_style":
          if (!window.testStyleUndo) throw new Error("Nenhum ajuste para desfazer.");
          return window.testStyleUndo(args.id);
        case "auto_discover_code_connect":
          return window.mockLinkSuggestions ?? [];
        case "save_design_baseline":
          window.testBaseline = { docId: args.docId, nodeId: args.nodeId };
          window.testDelta = { added: [], removed: [], changed: [] };
          return;
        case "compare_design_baseline":
          return window.testBaseline?.docId === args.docId && window.testBaseline?.nodeId === args.nodeId ? window.testDelta : null;
        case "design_grounding":
          return window.mockGrounding ?? { components: [], tokens: [], icons: [] };
        case "scan_repo_tokens":
          return window.mockRepoTokensScan ?? {
            repoPath: path,
            detectedFormat: "shadcn-css-vars",
            detectedModeStrategy: "class-dark",
            targetFiles: ["src/index.css"],
            cssPrefix: "--",
            repoTokens: [
              { name: "--primary", value: "#4F46E5", tokenType: "color", filePath: "src/index.css", mode: "Light" },
            ],
            suggestedMappings: [
              {
                id: "auto-brand-primary",
                figmaTokenName: "Brand/Primary",
                figmaCollection: "Semantic",
                tokenType: "color",
                codeToken: "--primary",
                usageHint: "bg-primary",
                modeValues: { Light: "#4F46E5" },
                source: "auto_discovered",
                notes: "Encontrado em src/index.css",
              },
            ],
            warnings: [],
          };
        case "update_ds_token_config": {
          window.tokenConfigRequests.push({ command, input: args.input });
          const id = workspace.activeDesignSystemId;
          workspace.designSystems = workspace.designSystems.map((ds) =>
            ds.id === id
              ? {
                  ...ds,
                  tokenConfig: structuredClone(args.input.tokenConfig),
                  ...(args.input.referenceTokens ? { referenceTokens: args.input.referenceTokens } : {}),
                }
              : ds
          );
          return structuredClone({ ...workspace, targetRepoPath: repoPath });
        }
        case "sync_figma_tokens_to_ds": {
          window.tokenConfigRequests.push({ command });
          const id = workspace.activeDesignSystemId;
          const figmaTokens = (window.mockTokensBundle?.tokens ?? []).filter(
            (t) => t.sourceKind === "figma_variable" || t.sourceKind === "figma_style"
          );
          workspace.designSystems = workspace.designSystems.map((ds) =>
            ds.id === id
              ? { ...ds, referenceTokens: figmaTokens.map((t) => ({ ...t, sourceKind: "profile" })) }
              : ds
          );
          return structuredClone({ ...workspace, targetRepoPath: repoPath });
        }
        case "write_generated_file":
          window.writtenGeneratedFiles.push({ relativePath: args.relativePath, content: args.content });
          return `${path}/${args.relativePath}`;
        case "acp_status": return sessions.get(mode) ?? session(mode);
        case "acp_inventory":
          return { provider: inferProvider(workspace.acpConfig), servers: [], skills: [], ...window.localResources };
        case "diagnose_agent": {
          const provider = inferProvider(args.config);
          (window.diagnosedProviders ??= []).push(provider);
          const needsApproval = !args.config.useMockAgent && !args.config.binary && workspace.detectedAgents.some((a) => a.provider === provider && a.usesNpxFallback && !a.npxTrusted);
          return { directories: ["/usr/local/bin"], executable: !needsApproval, needsApproval,
            login: args.config.useMockAgent ? null : true, acp: !needsApproval, version: needsApproval ? null : "1.2.3", mcpTools: 15 };
        }
        case "update_acp_config": {
          const incoming = args.config;
          const approved = !!incoming.approveNpxFallback;
          const { approveNpxFallback: _ignored, ...stored } = incoming;
          const nextProvider = inferProvider(stored);
          const prevProvider = inferProvider(workspace.acpConfig);
          const resetPreview =
            prevProvider !== nextProvider ||
            workspace.acpConfig.binary !== stored.binary ||
            JSON.stringify(workspace.acpConfig.args ?? []) !== JSON.stringify(stored.args ?? []) ||
            (workspace.acpConfig.model ?? null) !== (stored.model ?? null) ||
            !!workspace.acpConfig.useMockAgent !== !!stored.useMockAgent ||
            (workspace.acpConfig.attachMcpServer ?? true) !== (stored.attachMcpServer ?? true);
          currentDetectedAgents();
          if (approved && (nextProvider === "claude_code" || nextProvider === "codex")) {
            workspace.detectedAgents = workspace.detectedAgents.map((agent) =>
              agent.provider === nextProvider ? { ...agent, npxTrusted: true } : agent
            );
            if (window.detectedAgents) {
              window.detectedAgents = structuredClone(workspace.detectedAgents);
            }
          }
          for (const active of sessions.keys()) {
            listeners.get("acp:" + active)({ payload: { eventType: "disconnected", reason: "config" } });
          }
          sessions.clear();
          window.savedConfigs.push(incoming);
          workspace.acpConfig = stored;
          return {
            config: structuredClone(stored),
            detectedAgents: structuredClone(workspace.detectedAgents),
            resetPreview,
            reconnect: true,
          };
        }
        case "acp_set_config_option": {
          window.configOptionRequests.push(args);
          const current = sessions.get(mode);
          if (!current) throw new Error("Sessão desconectada");
          const option = current.details.options.find((o) => o.id === args.configId);
          if (args.configId === "mode" || option?.category === "mode") {
            throw new Error("O modo de permissão só pode ser alterado em Configurações.");
          }
          if (!option) throw new Error("Opção de sessão não encontrada: " + args.configId);
          option.current = String(args.value);
          const isModel = option.category === "model" || option.id === "model";
          const isDevinCloud =
            !current.isMock &&
            inferProvider(workspace.acpConfig) === "devin" &&
            (workspace.acpConfig.args ?? []).some((arg) => arg === "--cloud" || arg.startsWith("--cloud="));
          let updatedConfig = null;
          if (isModel && !current.isMock && !isDevinCloud) {
            workspace.acpConfig = { ...workspace.acpConfig, model: String(args.value) };
            updatedConfig = structuredClone(workspace.acpConfig);
          }
          return { session: structuredClone(current), config: updatedConfig };
        }
        case "import_shadcn_registry": {
          window.shadcnRequests.push(command);
          const { components, detectedBases } = window.registryImport;
          const profile = workspace.designSystems.find(ds => ds.id === workspace.activeDesignSystemId);
          profile.catalogComponents.push(...components);
          return structuredClone({
            workspace: { ...workspace, targetRepoPath: repoPath },
            importedCount: components.length,
            detectedBases,
          });
        }
        case "list_shadcn_registries":
          window.shadcnRequests.push(command);
          if (window.directoryOffline) throw new Error("Diretório indisponível");
          return [
            { name: "@community", description: "Community forms", homepage: "https://example.org/", items: 12, unavailable: false, featured: true },
            { name: "@offline", description: "", homepage: null, items: null, unavailable: true, featured: false },
          ];
        case "add_shadcn_registry": {
          window.shadcnRequests.push(command);
          const detected = workspace.detectedShadcn;
          if (detected.registries.includes(args.name)) throw new Error("Origem já cadastrada.");
          detected.registries.push(args.name);
          return structuredClone(detected);
        }
        case "use_shadcn_registry":
        case "remove_shadcn_registry": {
          window.shadcnRequests.push({ command, ...args });
          if (window.shadcnConfigError) throw new Error(window.shadcnConfigError);
          const detected = workspace.detectedShadcn;
          detected.registries = command.startsWith("use")
            ? [...detected.registries, args.name].sort() : detected.registries.filter((name) => name !== args.name);
          return structuredClone(detected);
        }
        case "inspect_shadcn_project":
          return structuredClone({ ...window.shadcnProject, pendingInstall: window.pendingInstall ?? null });
        case "search_shadcn_items":
          window.shadcnRequests.push({ command, ...args });
          await window.shadcnSearchDelay?.(args);
          return { items: [], total: 0, next: null, failed: [], ...structuredClone(window.shadcnPages?.(args) ?? {}) };
        case "view_shadcn_item":
          window.shadcnRequests.push({ command, ...args });
          if (window.shadcnViewError) throw new Error(window.shadcnViewError);
          return structuredClone({
            id: args.id, title: "", description: "", docs: "", files: [], dependencies: [], registryDependencies: [], bases: [],
            ...window.shadcnDetail,
          });
        case "plan_shadcn_add":
          window.shadcnRequests.push({ command, ...args });
          if (window.shadcnPlanError) throw new Error(window.shadcnPlanError);
          return {
            command: `npx shadcn@4.24.1 add ${args.items.join(" ")} --yes`, dependencies: ["cn"], other: ["2 CSS variables added"],
            files: [
              { path: "src/components/login-form.tsx", action: "create" },
              { path: "src/components/ui/button.tsx", action: "overwrite" },
              ...(window.shadcnPlanFiles ?? []),
            ],
            unimportedStyles: window.shadcnUnimported ?? [],
            pendingInstall: window.pendingInstall ?? null,
            revision: "r1",
          };
        case "add_shadcn_items":
          window.shadcnRequests.push({ command, ...args });
          if (window.shadcnAddError) throw new Error(window.shadcnAddError);
          return {
            workspace: structuredClone({ ...workspace, targetRepoPath: path }),
            created: ["src/components/login-form.tsx"],
            replaced: args.overwrite ? ["src/components/ui/button.tsx"] : [],
            kept: args.overwrite ? [] : ["src/components/ui/button.tsx"],
          };
        case "init_shadcn_project":
          window.shadcnRequests.push({ command, ...args });
          workspace.detectedShadcn = { uiAlias: "@/components/ui", registries: [], base: "radix", style: "radix-nova" };
          return structuredClone({ ...workspace, targetRepoPath: path });
        case "build_shadcn_registry":
          window.shadcnRequests.push(command);
          return { ...structuredClone(window.shadcnProject.registry), built: true };
        case "get_design_toolkit":
          return structuredClone(window.designToolkit);
        case "set_design_toolkit": {
          window.shadcnRequests.push({ command, ...args });
          const toolkit = window.designToolkit;
          toolkit.customized = !!args.choice;
          for (const kind of ["skills", "servers"]) {
            for (const entry of toolkit[kind]) entry.active = (args.choice?.[kind] ?? ["shadcn"]).includes(entry.id);
          }
          return structuredClone(toolkit);
        }
        case "install_design_skill":
          window.shadcnRequests.push({ command, ...args });
          window.designToolkit.skills.find((skill) => skill.id === args.id).installed = "yes";
          return structuredClone(window.designToolkit);
        case "acp_connect":
          if (args.approveMcps) window.shadcnRequests.push({ mode, packages: args.approveMcps });
          sessions.set(mode, { ...session(mode, true), designMcps: window.designToolkit.servers
            .filter((server) => args.approveMcps?.includes(server.package)).map((server) => server.id) });
          return sessions.get(mode);
        case "acp_disconnect":
          sessions.delete(mode);
          return;
        case "list_chat_history": {
          const bucket = chatThreads[mode];
          if (!bucket) break;
          return [...bucket.values()]
            .map(summarizeChat)
            .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
        }
        case "load_chat_thread": {
          const bucket = chatThreads[mode];
          const found = bucket?.get(args.chatId);
          if (!found) throw new Error("Conversa não encontrada no histórico.");
          window.chatHistoryRequests.push({ command, mode, chatId: args.chatId });
          return structuredClone(found);
        }
        case "save_chat_thread": {
          const thread = structuredClone(args.thread);
          const bucket = chatThreads[thread.mode];
          if (!bucket) break;
          const sanitized = {
            ...thread,
            turns: thread.turns.map((turn) => ({
              ...turn,
              mode: thread.mode,
              result: turn.result
                ? {
                    ...turn.result,
                    screenshot: null,
                    comparison: turn.result.comparison
                      ? { ...turn.result.comparison, reference: "", comparisonImage: undefined }
                      : turn.result.comparison,
                  }
                : undefined,
            })),
          };
          bucket.set(sanitized.id, sanitized);
          window.chatHistoryRequests.push({ command, mode: sanitized.mode, id: sanitized.id });
          return summarizeChat(sanitized);
        }
        case "rename_chat_thread": {
          const bucket = chatThreads[mode];
          const found = bucket?.get(args.chatId);
          if (!found) throw new Error("Conversa não encontrada no histórico.");
          const cleaned = args.title.replace(/\s+/g, " ").trim();
          if (!cleaned) throw new Error("Informe um título para a conversa.");
          found.title = cleaned;
          window.chatHistoryRequests.push({ command, mode, chatId: args.chatId, title: cleaned });
          return summarizeChat(found);
        }
        case "delete_chat_thread": {
          const bucket = chatThreads[mode];
          if (!bucket) break;
          bucket.delete(args.chatId);
          window.chatHistoryRequests.push({ command, mode, chatId: args.chatId });
          return;
        }
        case "acp_respond_permission":
          if (!permissions.has(args.requestId)) break;
          window.permissionResponses.push(args);
          permissions.get(args.requestId)();
          permissions.delete(args.requestId);
          return;
        case "acp_cancel_turn":
          cancelTurn();
          return;
        case "acp_send_prompt": {
          window.prompts.push(args);
          const current = sessions.get(mode);
          if (!current) throw new Error("Sessão desconectada");
          if (mode === "code") {
            // As in the backend, an install holds node_modules until it ends.
            if (devServer.status === "installing") {
              throw new Error("Aguarde a instalação das dependências para enviar o pedido.");
            }
            codeTurn = true;
          }
          await Promise.all(window.permissionRequests.map((request, index) =>
            new Promise((resolve) => {
              const id = `permit-${index + 1}`;
              permissions.set(id, resolve);
              listeners.get("acp:" + mode)({ payload: {
                eventType: "permission_request", request_id: id, session_id: current.sessionId,
                options: [{ optionId: "once", kind: "allow_once", name: "Allow once" }], ...request,
              } });
            })
          ));
          if (mode === "code") codeTurn = false;
          const tokenReply =
            (args.taskKind === "tokens_suggest" || args.taskKind === "tokens_configure") &&
            window.mockTokenProposal
              ? `Analisei os tokens do projeto.\n\n\`\`\`figmify-token-proposal\n${JSON.stringify(window.mockTokenProposal, null, 2)}\n\`\`\``
              : "Resposta de " + mode;
          const replyChunks = Array.isArray(window.mockAgentReply)
            ? window.mockAgentReply
            : [typeof window.mockAgentReply === "string" ? window.mockAgentReply : tokenReply];
          // As in the backend, only the start of the reasoning is reported, without its text.
          if (window.agentThinking) {
            listeners.get("acp:" + mode)({ payload: {
              eventType: "session_update", session_id: current.sessionId, update_type: "agent_thought_chunk", text: null, raw: {},
            } });
            await window.agentThinking;
          }
          const empty = window.emptyResponses > 0;
          if (empty) window.emptyResponses--;
          for (const chunk of empty ? [] : replyChunks) {
            listeners.get("acp:" + mode)({ payload: {
              eventType: "session_update", session_id: current.sessionId,
              update_type: "agent_message_chunk", text: chunk,
            } });
          }
          const cancelled = new Promise((resolve) => { cancelTurn = () => resolve(true); });
          const stopped = await Promise.race([window.replyHold, cancelled]) === true;
          if (window.agentError) throw window.agentError;
          return {
            checkpoint: mode === "code" ? window.checkpoint : null,
            model: "modelo-" + mode, appliedSkills: [], stopReason: stopped ? "cancelled" : empty ? "empty_response" : "end_turn", warnings: [],
            tokenBaseline: String(args.taskKind).startsWith("tokens_") ? window.mockTokenBaseline ?? null : null,
            activity: { completedTools: 0, failedTools: 0, filesWritten: [] }, screenshot: null,
            ...(current.devtoolsAttached && window.saveCapture ? {
              activity: { completedTools: 1, failedTools: 0, filesWritten: ["index.html"] },
              screenshot: frame().image, screenshotPath: ".figmify/preview-studio.png",
              comparison: args.visualReference ? window.visualComparison : null,
            } : {}),
          };
        }
        case "inspect_fast_refresh":
          if (window.inspectionError) throw window.inspectionError;
          return window.fastRefreshPlan ?? null;
        case "configure_fast_refresh":
          window.fastRefreshRequests.push(args);
          if (window.configureDelay) await window.configureDelay;
          if (window.configureError) throw window.configureError;
          window.configuredFile = window.fastRefreshPlan.configFile;
          window.fastRefreshPlan = null;
          return;
        case "dev_server_state": {
          planBeforeInstall = null;
          const plan = window.devServerPlan;
          if (devServer.status === "stopped" || devServer.status === "available") {
            const id = args.targetId ?? devServer.activeTargetId ?? plan?.recommendedId;
            if (!offerVite(plan?.targets.find(t => t.id === id)) && devServer.status === "available") {
              devServer = { ...devServer, activeTargetId: null, status: "stopped", candidates: [],
                logs: [{ id: 1, stream: "system", text: "Nenhuma instância do Vite disponível para este projeto." }] };
            }
          }
          return devServerSnapshot();
        }
        case "project_environment": {
          window.environmentRequests.push(args.targetId);
          const tool = (name, version, helpUrl) => ({ name, ok: true, version, required: null, helpUrl });
          return structuredClone(window.projectEnvironment ?? {
            node: tool("Node.js", "24.1.0", "https://nodejs.org/pt-br/download"),
            manager: tool("npm", "11.3.0", "https://nodejs.org/pt-br/download"),
            chrome: tool("Google Chrome", null, "https://www.google.com/chrome/"),
          });
        }
        case "start_dev_server": {
          window.devServerRequests.push({ command, ...args });
          const plan = window.devServerPlan;
          const target = plan?.targets?.find((t) => t.id === args.targetId);
          if (!target) throw new Error("O script selecionado mudou.");
          if (!target.trusted && !args.trust) throw new Error("Confirme o comando antes de iniciar.");
          if (args.trust) target.trusted = true;
          if (window.devServerStartError) throw new Error(window.devServerStartError);
          planBeforeInstall = null;
          if (offerVite(target)) return emitDevServer();
          const url = window.devServerUrl ?? `http://localhost:${target.defaultPort ?? 5173}/`;
          const port = target.defaultPort ?? 5173;
          devServer = {
            repoPath: devServer.repoPath,
            external: false,
            status: window.devServerStayStarting ? "starting" : "running",
            activeTargetId: target.id,
            url: window.devServerStayStarting ? null : url,
            port: window.devServerStayStarting ? null : port,
            error: null,
            candidates: [],
            plan,
            logs: [
              { id: 1, stream: "system", text: `Iniciando ${target.frameworkLabel} com \`${target.displayCommand}\`…` },
              ...(window.devServerStayStarting ? [] : [{ id: 2, stream: "stdout", text: `Local: ${url}` }]),
            ],
          };
          return emitDevServer();
        }
        case "run_project":
        case "install_dependencies": {
          window.devServerRequests.push({ command, ...args });
          const target = devServerSnapshot().plan?.targets.find(t => t.id === args.targetId)
            && window.devServerPlan.targets.find(t => t.id === args.targetId);
          if (!target) throw new Error("Invalid input: O script selecionado mudou.");
          if (["installing", "starting"].includes(devServer.status) && devServer.activeTargetId === target.id) {
            return devServerSnapshot();
          }
          const absent = ["missing", "outdated"].includes(target.install.state);
          if (command === "install_dependencies") {
            if (!target.install.trusted) {
              throw new Error("Invalid input: Confirme a instalação das dependências antes de continuar.");
            }
            if (!absent) return devServerSnapshot();
          } else {
            authorizeRun(target, absent, args);
          }
          // Refusals that depend on the machine, one for each request.
          const refusal = window.runRefusals.shift();
          if (refusal) throw new Error(refusal);
          const installs = absent || !!args.forceInstall;
          if (installs && (codeTurn || window.nodeModulesLocked)) {
            throw new Error("Invalid input: O agente está alterando o projeto. A instalação começa quando ele terminar.");
          }
          if (installs) return startInstall(target, command === "run_project");
          return offerVite(target) ? emitDevServer() : startInstalled(target, false);
        }
        case "stop_dev_server":
          window.devServerRequests.push({ command });
          if (window.devServerStopError) throw new Error(window.devServerStopError);
          return stopServer();
        case "resolve_dev_server_conflict":
        case "restart_dev_server": {
          window.devServerRequests.push({ command, ...args });
          if (command === "resolve_dev_server_conflict") {
            const ticket = devServer.candidates.find(item => item.id === args.conflictId);
            if (!ticket) throw new Error("O processo mudou.");
            devServer.candidates = [];
            if (window.devServerConflictError) {
              devServer.status = args.action === "connect" ? "stopped" : "error";
              if (args.action === "connect") devServer.activeTargetId = null;
              devServer.error = window.devServerConflictError;
              emitDevServer();
              throw new Error(devServer.error);
            }
            if (args.action === "connect" && ticket.url) {
              devServer = {
                ...devServer, status: "running", external: true, url: ticket.url, port: ticket.port,
                logs: [{ id: 1, stream: "system", text: `Conectado a ${ticket.url}` }], error: null,
              };
              return emitDevServer();
            }
            if (args.action !== "restart") throw new Error("Ação inválida.");
            window.viteInstances = window.viteInstances?.filter(item => item.id !== ticket.id);
          }
          const plan = window.devServerPlan;
          const targetId = devServer.activeTargetId ?? plan?.recommendedId;
          const target = plan?.targets?.find((t) => t.id === targetId);
          if (!target) throw new Error("Nenhum servidor identificado para reiniciar.");
          const url = window.devServerUrl ?? `http://localhost:${target.defaultPort ?? 5173}/`;
          const port = target.defaultPort ?? 5173;
          devServer = {
            repoPath: devServer.repoPath,
            status: "running",
            external: false,
            activeTargetId: target.id,
            url,
            port,
            error: null,
            candidates: [],
            plan,
            logs: [
              { id: 1, stream: "system", text: `Iniciando ${target.frameworkLabel} com \`${target.displayCommand}\`…` },
              { id: 2, stream: "stdout", text: `Local: ${url}` },
            ],
          };
          return emitDevServer();
        }
        case "clear_dev_server_logs":
          window.devServerRequests.push({ command });
          if (window.devServerClearError) throw new Error(window.devServerClearError);
          devServer = { ...devServer, logs: [] };
          return emitDevServer();
        case "workbench_preview_state":
          return structuredClone({
            ...workbenchPreview,
            plan: window.workbenchPreviewPlan ?? null,
            unsupportedReason: window.workbenchPreviewUnsupported ?? null,
          });
        case "start_workbench_preview": {
          window.workbenchPreviewRequests.push({ command, ...args });
          const plan = window.workbenchPreviewPlan;
          if (!plan) throw new Error("Nenhum projeto React com Vite foi detectado.");
          if (plan.revision !== args.revision) throw new Error("A configuração do projeto mudou.");
          if (!plan.trusted && !args.trust) throw new Error("Confirme a execução local antes de iniciar.");
          if (args.trust) plan.trusted = true;
          if (window.workbenchPreviewStartError) throw new Error(window.workbenchPreviewStartError);
          const port = window.workbenchPreviewPort ?? 54321;
          const baseUrl = window.workbenchPreviewBaseUrl ?? `http://127.0.0.1:${port}`;
          workbenchPreview = {
            repoPath: path,
            status: "running",
            baseUrl,
            port,
            token: window.workbenchPreviewToken ?? "mock-workbench-token",
            error: null,
            unsupportedReason: null,
            plan,
            logs: [
              { id: 1, stream: "system", text: "Iniciando prévia real…" },
              { id: 2, stream: "system", text: `Prévia real pronta em 127.0.0.1:${port}` },
            ],
          };
          return emitWorkbenchPreview();
        }
        case "stop_workbench_preview":
          window.workbenchPreviewRequests.push({ command });
          workbenchPreview = {
            ...workbenchPreview,
            status: "stopped",
            baseUrl: null,
            port: null,
            token: null,
            error: null,
            logs: [...workbenchPreview.logs, { id: workbenchPreview.logs.length + 1, stream: "system", text: "Prévia real encerrada." }],
          };
          return emitWorkbenchPreview();
        case "list_repository_directory":
          if (relativePath === "") {
            const entries = [{ name: "src", directory: true }];
            if (window.configuredFile) entries.push({ name: window.configuredFile, directory: false });
            return { entries, truncated: false };
          }
          if (relativePath === "src") {
            return {
              entries: [
                { name: "components", directory: true },
                { name: "Card.tsx", directory: false },
              ],
              truncated: false,
            };
          }
          if (relativePath === "src/components") {
            return { entries: [{ name: "landing", directory: true }, { name: "ui", directory: true }], truncated: false };
          }
          if (relativePath === "src/components/landing") {
            return { entries: [{ name: "ChristmasScene.tsx", directory: false }], truncated: false };
          }
          if (relativePath === "src/components/ui") {
            return { entries: [{ name: "Button.tsx", directory: false }], truncated: false };
          }
          break;
        case "read_repository_file":
          if (relativePath === "src/Card.tsx") return "export function Card() {\n  return <h1>Produtos</h1>;\n}\n";
          if (relativePath === "src/components/landing/ChristmasScene.tsx") {
            return "export function ChristmasScene() {\n  return <div />;\n}\n";
          }
          if (relativePath === "src/components/ui/Button.tsx") {
            return "export function Button() {\n  return <button />;\n}\n";
          }
          break;
        case "resolve_component_source": {
          if (window.resolvedComponentSources?.[args.componentName]) {
            return window.resolvedComponentSources[args.componentName];
          }
          if (args.importPath && !args.importPath.startsWith("@/") && !args.importPath.startsWith(".")) {
            return {
              displayPath: `node_modules/${args.importPath}/${args.componentName}.d.ts`,
              sourceKind: "dependency",
              content: `export declare function ${args.componentName}(): JSX.Element;\n`,
            };
          }
          if (args.filePath && args.filePath.startsWith("src/components/landing/")) {
            return { displayPath: args.filePath, sourceKind: "repository", content: null };
          }
          if (args.filePath === "src/components/ui/Button.tsx") {
            return { displayPath: args.filePath, sourceKind: "repository", content: null };
          }
          return { displayPath: args.filePath || args.importPath, sourceKind: "profile", content: null };
        }
        case "open_code_browser":
          window.browserRequests.push(args);
          // The Chrome of an attached session is replaced, so that session ends even without sharing.
          if ((args.share || sessions.get("code")?.devtoolsAttached) && sessions.delete("code")) {
            window.disconnections.push("sharing");
            listeners.get("acp:code")({ payload: { eventType: "disconnected", reason: "sharing" } });
          }
          browser = args;
          index = 0;
          history.splice(0, history.length, args.url);
          return { id: "browser-1", devtools: args.share, frame: frame() };
        case "share_code_browser":
          if (!browser || args.id !== "browser-1") break;
          window.browserRequests.push({ command: "share_code_browser", id: args.id });
          if (sessions.delete("code")) {
            listeners.get("acp:code")({ payload: { eventType: "disconnected", reason: "sharing" } });
          }
          browser = { ...browser, share: true };
          return { id: "browser-1", devtools: true, frame: frame() };
        case "compare_code_browser":
          if (args.reference.width !== browser.width || args.reference.height !== browser.height) break;
          if (window.comparisonError) throw new Error(window.comparisonError);
          window.manualReference = args.reference;
          return {image: frame().image, comparison:{reference: frame().image, checks:0,
            final:{width:browser.width,height:browser.height,pctAbove16:0,above16:0,total:748800,maeRgb:0,regions:[]}}};
        case "code_browser_action":
          if (!browser || args.id !== "browser-1") break;
          window.browserActions.push(args.action.kind);
          if (args.action.kind === "freezePicker") window.pickerFrozen = args.action.enabled;
          if (args.action.kind === "diagnostics" && args.action.clear) window.previewDiagnostics = [];
          if (args.action.kind === "frame" && window.frameFailures > 0) {
            window.frameFailures--;
            if (window.frameDelay) await window.frameDelay;
            throw new Error("O Chrome demorou a responder.");
          }
          if (args.action.kind === "frame" && window.liveImage) return { ...frame(), image: window.liveImage };
          if (args.action.kind === "resize") {
            browser.width = args.action.width;
            browser.height = args.action.height;
          } else if (args.action.kind === "navigate") {
            history.splice(++index, history.length, args.action.url);
          } else if (args.action.kind === "back") index--;
          else if (args.action.kind === "forward") index++;
          return frame();
        case "code_browser_viewports": {
          if (!browser || args.id !== "browser-1") break;
          (window.gridRequests ??= []).push(args.sizes);
          return args.sizes.map((size) => ({ ...frame(), ...size }));
        }
        case "capture_browser_to_canvas": {
          if (!browser || args.id !== "browser-1") break;
          const docId = "capture", frameId = "1:10";
          const root = {
            docId, id: frameId, nodeType: "FRAME", name: "Captura local",
            width: browser.width, height: browser.height, x: 0, y: 0, rotation: 0, opacity: 1, visible: true,
            fills: [], strokes: [], effects: [], children: [], boundVariables: {}, variantProperties: {},
          };
          const doc = {
            id: docId, name: "Captura local.fig", role: "screen", pages: [{ ...root, id: "0:1", nodeType: "CANVAS", name: "Telas", children: [root] }],
            images: {}, components: [], variableCollections: [], variables: [], nodeCount: 2,
          };
          workspace.documents.push(doc);
          workspace.history[docId] = { dirty: true, canUndo: true };
          return { workspace: structuredClone({ ...workspace, targetRepoPath: path }), docId, frameId, truncated: false };
        }
        case "inspect_code_browser_element": {
          if (!browser || args.id !== "browser-1") break;
          window.inspectedPoints.push(args);
          if (window.inspectFailure) throw new Error("Falha ao inspecionar o elemento.");
          const depth = args.ancestorDepth ?? 0;
          if (Array.isArray(window.mockInspectedElements)) {
            return window.mockInspectedElements[depth] ?? null;
          }
          const pageUrl = history[index] ?? browser.url;
          if (depth === 0) {
            return {
              tag: "button",
              id: "checkout-cta",
              classes: ["btn", "btn-primary"],
              selector: "button#checkout-cta",
              role: "button",
              ariaLabel: "Finalizar pedido",
              testId: "submit-order",
              textPreview: "Finalizar pedido",
              componentName: "PrimaryButton",
              componentStack: ["PrimaryButton", "CheckoutForm", "CheckoutPage"],
              sourceLocation: "src/components/PrimaryButton.tsx:42",
              rect: { x: 92, y: 126, width: 180, height: 48 },
              styles: {
                display: "inline-flex",
                color: "rgb(255, 255, 255)",
                backgroundColor: "rgb(72, 59, 232)",
                fontFamily: "Inter",
                fontSize: "14px",
                fontWeight: "600",
                padding: "10px 16px",
                borderRadius: "8px",
              },
              ancestorDepth: 0,
              hasParent: true,
              pageUrl,
            };
          }
          return {
            tag: "section",
            id: null,
            classes: ["checkout-card"],
            selector: "section.checkout-card",
            role: null,
            ariaLabel: null,
            testId: "checkout-card",
            textPreview: "Resumo do pedido Finalizar pedido",
            componentName: "CheckoutForm",
            componentStack: ["CheckoutForm", "CheckoutPage"],
            sourceLocation: "src/components/CheckoutForm.tsx:18",
            rect: { x: 40, y: 80, width: 320, height: 200 },
            styles: {
              display: "flex",
              backgroundColor: "rgb(255, 255, 255)",
              padding: "24px",
              gap: "16px",
              borderRadius: "12px",
            },
            ancestorDepth: depth,
            hasParent: false,
            pageUrl,
          };
        }
        case "close_code_browser":
          if (args.id !== "browser-1") break;
          if (browser.share && sessions.delete("code")) {
            listeners.get("acp:code")({ payload: { eventType: "disconnected", reason: "closed" } });
          }
          browser = undefined;
          return;
      }
      window.unexpectedCommands.push({ command, args });
      throw new Error("Comando inesperado: " + command);
    },
  };
}
