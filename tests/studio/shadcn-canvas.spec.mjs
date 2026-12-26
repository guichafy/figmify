import themeSample from "./shadcn-metrics.json" with { type: "json" };
import { test, expect, holdAnswer, origin, readPixels, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (scope, name) => scope.getByRole("button", { name, exact: true });
async function openAdvanced(dialog) {
  await dialog.getByRole("tab", { name: "Avançado" }).click();
  for (const title of ["Aparência", "Cores", "Tipografia e efeitos", "Acessibilidade", "Importar", "Código"]) {
    await dialog.getByText(title, { exact: true }).click();
  }
}

function seedShadcnWorkspace(sample) {
  window.shadcnSample = sample;
  const variants = [];
  for (const variant of ["default", "secondary", "destructive", "outline", "ghost", "link"]) {
    for (const size of ["default", "sm", "lg", "icon"]) {
      variants.push({
        symbolId: `sym:btn-${variant}-${size}`,
        name: `variant=${variant}, size=${size}`,
        componentKey: `shadcn:button/${variant}/${size}`,
        properties: { variant, size },
      });
    }
  }

  const buttonSet = {
    setId: "set:button",
    setName: "Button",
    docId: "doc-lib",
    properties: {
      variant: ["default", "secondary", "destructive", "outline", "ghost", "link"],
      size: ["default", "sm", "lg", "icon"],
    },
    propDefs: [
      { id: "p-bool-left", name: "showLeftIcon", propType: "BOOLEAN", defaultValue: false, preferredValues: [] },
      {
        id: "p-swap-left",
        name: "leftIcon",
        propType: "INSTANCE_SWAP",
        defaultValue: "shadcn:icon/search",
        preferredValues: ["shadcn:icon/search", "shadcn:icon/plus", "shadcn:icon/sparkles"],
      },
      { id: "p-text-label", name: "label", propType: "TEXT", defaultValue: "Button", preferredValues: [] },
    ],
    variants,
  };

  const extraSets = [
    {
      setId: "set:input",
      setName: "Input",
      docId: "doc-lib",
      properties: { state: ["default", "error"] },
      propDefs: [],
      variants: [
        { symbolId: "sym:input-default", name: "state=default", componentKey: "shadcn:input/default", properties: { state: "default" } },
      ],
    },
    {
      setId: "set:card",
      setName: "Card",
      docId: "doc-lib",
      properties: { variant: ["default"] },
      propDefs: [],
      variants: [
        { symbolId: "sym:card-default", name: "variant=default", componentKey: "shadcn:card/default", properties: { variant: "default" } },
      ],
    },
    {
      setId: "set:alert",
      setName: "Alert",
      docId: "doc-lib",
      properties: { variant: ["default", "destructive"] },
      propDefs: [],
      variants: [
        { symbolId: "sym:alert-default", name: "variant=default", componentKey: "shadcn:alert/default", properties: { variant: "default" } },
      ],
    },
  ];

  const iconSymbol = (id, name, path) => ({
    id,
    docId: "doc-lib",
    name,
    nodeType: "SYMBOL",
    visible: true,
    opacity: 1,
    x: 0,
    y: 0,
    width: 16,
    height: 16,
    cornerRadius: 0,
    cornerRadii: null,
    fills: [],
    strokes: [],
    strokeWeight: 1.5,
    effects: [],
    autoLayout: null,
    text: null,
    componentKey: `shadcn:icon/${name}`,
    isComponentSet: false,
    instanceRef: null,
    boundVariables: {},
    variantProperties: {},
    vectorPaths: [{ data: path, windingRule: "NONZERO" }],
    children: [],
  });

  const libDoc = {
    id: "doc-lib",
    name: "Biblioteca.ds.fig",
    filePath: "/projects/Loja/Biblioteca.ds.fig",
    role: "design_system",
    figmaVersion: 101,
    magic: "fig-kiwi",
    nodeCount: 10,
    pages: [
      {
        id: "0:2",
        docId: "doc-lib",
        name: "Icons (Lucide)",
        nodeType: "CANVAS",
        visible: true,
        opacity: 1,
        x: 0,
        y: 0,
        width: 0,
        height: 0,
        cornerRadius: 0,
        cornerRadii: null,
        fills: [],
        strokes: [],
        strokeWeight: 0,
        effects: [],
        autoLayout: null,
        text: null,
        componentKey: null,
        isComponentSet: false,
        instanceRef: null,
        boundVariables: {},
        variantProperties: {},
        children: [
          iconSymbol("20:1", "search", "M7 2a5 5 0 1 0 0 10 5 5 0 0 0 0-10Zm7 12-3.5-3.5"),
          iconSymbol("20:2", "plus", "M8 2v12M2 8h12"),
          iconSymbol("20:3", "sparkles", "M8 1l1.5 5.5L15 8l-5.5 1.5L8 15l-1.5-5.5L1 8l5.5-1.5Z"),
        ],
      },
    ],
    components: [],
    variables: [],
    variableCollections: [],
    images: {},
    thumbnailDataUri: null,
  };

  const screenDoc = {
    id: "doc-screen",
    name: "Telas.fig",
    filePath: "/projects/Loja/Telas.fig",
    role: "screen",
    figmaVersion: 101,
    magic: "fig-kiwi",
    nodeCount: 2,
    pages: [
      {
        id: "1:0",
        docId: "doc-screen",
        name: "Telas",
        nodeType: "CANVAS",
        visible: true,
        opacity: 1,
        x: 0,
        y: 0,
        width: 0,
        height: 0,
        cornerRadius: 0,
        cornerRadii: null,
        fills: [],
        strokes: [],
        strokeWeight: 0,
        effects: [],
        autoLayout: null,
        text: null,
        componentKey: null,
        isComponentSet: false,
        instanceRef: null,
        boundVariables: {},
        variantProperties: {},
        children: [
          {
            id: "1:1",
            docId: "doc-screen",
            name: "Login",
            nodeType: "FRAME",
            visible: true,
            opacity: 1,
            x: 0,
            y: 0,
            width: 1040,
            height: 720,
            cornerRadius: 0,
            cornerRadii: null,
            fills: [{ paintType: "SOLID", visible: true, opacity: 1, color: { r: 0.04, g: 0.04, b: 0.05, a: 1 }, imageHash: null, boundVariable: "color/background" }],
            strokes: [],
            strokeWeight: 0,
            effects: [],
            autoLayout: null,
            text: null,
            componentKey: null,
            isComponentSet: false,
            instanceRef: null,
            boundVariables: { fill: "color/background" },
            activeModeId: "10:12",
            activeModes: { "10:1": "10:12", "10:2": "10:21" },
            variantProperties: {},
            children: [],
          },
        ],
      },
    ],
    components: [],
    variables: [],
    variableCollections: [],
    images: {},
    thumbnailDataUri: null,
  };

  const variableCollections = [
    {
      id: "10:1",
      name: "Theme",
      defaultModeId: "10:12",
      modes: [
        { modeId: "10:11", name: "Light" },
        { modeId: "10:12", name: "Dark" },
      ],
    },
    {
      id: "10:2",
      name: "Style",
      defaultModeId: "10:21",
      modes: [
        { modeId: "10:21", name: "Vega" },
        { modeId: "10:22", name: "Nova" },
        { modeId: "10:23", name: "Maia" },
        { modeId: "10:24", name: "Lyra" },
      ],
    },
  ];

  window.projectDocuments = {
    documents: [libDoc, screenDoc],
    componentSets: [buttonSet, ...extraSets],
    variableCollections,
    availableModes: [
      { modeId: "10:11", name: "Light" },
      { modeId: "10:12", name: "Dark" },
    ],
  };
}

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.addInitScript(seedShadcnWorkspace, themeSample);
  await page.goto(origin);
});

test.afterEach(async ({ page }) => {
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

test("opens the selected Light Maia frame with mixed modes without editing the project", async ({ page }) => {
  await page.evaluate(() => {
    const frames = window.projectDocuments.documents[1].pages[0].children;
    frames.push(structuredClone({ ...frames[0], id: "1:2", name: "Home", x: 1100 }));
    frames[0].activeModeId = "10:11";
    frames[0].activeModes = { "10:1": "10:11", "10:2": "10:23" };
  });
  await button(page, "Abrir projeto").click();
  await page.getByRole("tab", { name: "Layers" }).click();
  await button(page.getByRole("complementary", { name: /Arquivos Figma/ }), "Login").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await openAdvanced(dialog);
  await expect(dialog.getByRole("button", { name: /Maia/ })).toHaveAttribute("aria-pressed", "true");
  await expect(button(dialog, "Claro")).toHaveAttribute("aria-pressed", "true");
  await expect(dialog).toContainText("Vários");
  await expect.poll(() => page.evaluate(() => window.previewShadcnThemeRequests?.at(-1)?.edits)).toEqual([]);
  await expect(button(dialog, "Aplicar tema")).toBeDisabled();
  await button(dialog, "Escuro").click();
  await expect(button(dialog, "Aplicar tema")).toBeDisabled();
  await button(dialog, "Cancelar").click();
  expect(await page.evaluate(() => window.applyShadcnThemeRequests ?? [])).toEqual([]);
});

test("distinguishes the preview style from legacy projects with native screen modes", async ({ page }) => {
  await page.evaluate(() => {
    const project = window.projectDocuments;
    const screen = project.documents[1];
    project.documents = [screen];
    project.variableCollections = [];
    project.detectedShadcn = { style: "default", base: "radix", registries: [] };
    const frames = screen.pages[0].children;
    frames[0].activeModes = {};
    frames[0].activeModeId = "light";
    frames.push({ ...frames[0], id: "1:2", name: "Home", x: 1100, activeModeId: "dark" });
  });
  await button(page, "Abrir projeto").click();
  await page.getByRole("tab", { name: "Layers" }).click();
  await button(page.getByRole("complementary", { name: /Arquivos Figma/ }), "Login").click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  for (const style of ["default", "new-york", "new-york-v4"]) {
    await page.evaluate((style) => window.emitCatalogUpdate({
      detectedShadcn: { style, base: "radix", registries: [] },
    }), style);
    await button(page, "Tema shadcn").first().click();
    await expect(dialog).toContainText(`Estilo legado no código (${style})`);
    await expect(dialog).toContainText("Amostra em Vega");
    await expect(button(dialog, "Claro")).toHaveAttribute("aria-pressed", "true");
    await expect(dialog).toContainText("Vários");
    await button(dialog, "Cancelar").click();
  }
});

test("offers the offline library and keeps Base UI when an existing project has no components.json", async ({ page }) => {
  await page.evaluate(async () => {
    const { designSystems } = await window.__TAURI_INTERNALS__.invoke("get_workspace_state", {});
    const base = { ...designSystems[0], id: "shadcn-base-ui", name: "shadcn/ui · Base UI", primitives: "base-ui" };
    window.attachedShadcnLibrary = window.projectDocuments;
    window.projectDocuments = {
      documents: window.projectDocuments.documents.filter((doc) => doc.role === "screen"),
      designSystems: [base],
      activeDesignSystemId: base.id,
    };
  });
  await button(page, "Abrir projeto").click();
  await page.getByRole("tab", { name: "Assets" }).click();
  await button(page, "Adicionar biblioteca shadcn/ui").click();
  await expect(button(page, "Adicionar biblioteca shadcn/ui")).toBeHidden();
  await expect(button(page, "Inserir Button")).toBeVisible();
  expect(await page.evaluate(() => window.attachShadcnLibraryCalls)).toHaveLength(1);
  await button(page, "Tema shadcn").first().click();
  await expect.poll(() => page.evaluate(() => window.previewShadcnThemeRequests?.at(-1)?.base)).toBe("base");
});

test("instantiates real shadcn library Button from Assets, edits VARIANT/BOOLEAN/INSTANCE_SWAP/TEXT props, switches Theme+Style modes and applies tweakcn theme", async ({ page }) => {
  await button(page, "Abrir projeto").click();

  // Select Telas.fig -> Login frame
  const sidebar = page.getByRole("complementary", { name: /Arquivos Figma/ });
  await page.getByRole("tab", { name: /Layers/ }).click();
  await sidebar.getByRole("button", { name: "Login", exact: true }).click();

  // 1. Assets tab shows pt-BR categories and Button with 24 variantes; clicking + instantiates real library symbol
  await page.getByRole("tab", { name: "Assets" }).click();
  await expect(sidebar).toContainText("Ações");
  await expect(sidebar).toContainText("Formulários");
  await expect(sidebar).toContainText("Estrutura");
  await expect(sidebar).toContainText("Feedback");
  await expect(sidebar).toContainText("24 variantes");

  await sidebar.getByRole("button", { name: "Inserir Button" }).click();
  const instCalls = await page.evaluate(() => window.instantiateComponentRequests);
  expect(instCalls).toHaveLength(1);
  expect(instCalls[0]).toMatchObject({
    targetDocId: "doc-screen",
    parentId: "1:1",
    symbolDocId: "doc-lib",
    symbolNodeId: "sym:btn-default-default",
  });

  // 2. Select instantiated Button in Layers, edit VARIANT, BOOLEAN, INSTANCE_SWAP and TEXT
  await page.getByRole("tab", { name: /Layers/ }).click();
  await sidebar.getByRole("button", { name: /^Button/ }).click();

  const inspector = page.getByRole("complementary", { name: "Inspetor de propriedades" });

  // Switch VARIANT -> outline
  await inspector.getByLabel("Propriedade variant").selectOption("outline");
  expect(await page.evaluate(() => window.switchVariantRequests.at(-1))).toMatchObject({
    docId: "doc-screen",
    nodeId: "inst:1",
    variantProps: { variant: "outline", size: "default" },
  });

  // Toggle BOOLEAN -> showLeftIcon = true
  const boolSwitch = inspector.getByRole("switch", { name: "Alternar showLeftIcon" });
  await expect(boolSwitch).toHaveAttribute("aria-checked", "false");
  await boolSwitch.click();
  await expect(boolSwitch).toHaveAttribute("aria-checked", "true");

  // Open INSTANCE_SWAP popover -> choose plus
  await inspector.getByRole("button", { name: "Trocar instância leftIcon" }).click();
  const iconDialog = inspector.getByRole("dialog", { name: "Selecionar ícone para leftIcon" });
  await expect(iconDialog).toBeVisible();
  await iconDialog.getByRole("button", { name: "Ícone plus" }).click();
  await expect(iconDialog).toBeHidden();

  // Edit TEXT -> label = "Continuar"
  const labelInput = inspector.getByLabel("Propriedade de texto label");
  await labelInput.fill("Continuar");
  await labelInput.press("Enter");

  const propCalls = await page.evaluate(() => window.instancePropertyRequests);
  expect(propCalls).toEqual([
    { docId: "doc-screen", nodeId: "inst:1", propName: "showLeftIcon", value: true },
    { docId: "doc-screen", nodeId: "inst:1", propName: "leftIcon", value: "shadcn:icon/plus" },
    { docId: "doc-screen", nodeId: "inst:1", propName: "label", value: "Continuar" },
  ]);

  // 3. Switch simultaneous multi-collection modes Theme (Light) and Style (Nova) from frame toolbar
  await page.getByRole("button", { name: "Modos de 2 coleções" }).click();
  await page.getByLabel("Modo da coleção Theme").selectOption("10:11");
  await page.getByLabel("Modo da coleção Style").selectOption("10:22");
  const modeCalls = await page.evaluate(() => window.collectionModeRequests);
  expect(modeCalls).toEqual([
    { docId: "doc-screen", nodeId: "1:1", collectionId: "10:1", modeId: "10:11" },
    { docId: "doc-screen", nodeId: "1:1", collectionId: "10:2", modeId: "10:22" },
  ]);

  // 4. Open Tema shadcn dialog, paste tweakcn CSS with WCAG warning, test Cancel (no mutation), then Apply
  await page.getByRole("button", { name: "Tema shadcn", exact: true }).first().click();
  const themeDialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await expect(themeDialog).toBeVisible();

  await openAdvanced(themeDialog);
  await themeDialog.getByRole("tab", { name: "Importar tweakcn CSS" }).click();
  await themeDialog
    .getByLabel("CSS do tema tweakcn ou shadcn")
    .fill(":root { --background: #FFFFFF; --foreground: #777777; }");
  await button(themeDialog, "Ler CSS").click();
  await expect(themeDialog.getByRole("alert")).toContainText("Avisos de contraste WCAG");

  // Cancel must NOT apply any mutation
  await button(themeDialog, "Cancelar").click();
  await button(page, "Descartar ajustes").click();
  await expect(themeDialog).toBeHidden();
  expect(await page.evaluate(() => window.applyShadcnThemeRequests ?? [])).toEqual([]);

  // Reopen, pick Lyra (verify locked radius) and apply theme
  await page.getByRole("button", { name: "Tema shadcn", exact: true }).first().click();
  await expect(themeDialog).toBeVisible();
  await openAdvanced(themeDialog);
  await themeDialog.getByRole("button", { name: /Lyra/ }).click();
  await expect(themeDialog.getByLabel("Raio de borda")).toBeDisabled();
  await button(themeDialog, "Aplicar tema").click();
  await expect(themeDialog).toBeHidden();

  const applied = await page.evaluate(() => window.applyShadcnThemeRequests);
  expect(applied).toHaveLength(1);
  expect(applied[0]).toMatchObject({ style: "lyra", radius: "0rem", syncToCode: false });
  await button(page, "Tema shadcn").first().click();
  await openAdvanced(themeDialog);
  await expect(themeDialog.getByRole("button", { name: /Lyra/ })).toHaveAttribute("aria-pressed", "true");
  await expect(button(themeDialog, "Claro")).toHaveAttribute("aria-pressed", "true");
  await expect(button(themeDialog, "Aplicar tema")).toBeDisabled();
});

async function openContextProject(page) {
  await page.evaluate(() => {
    const { documents: [library, screen], componentSets } = window.projectDocuments;
    const icons = library.pages[0];
    for (const name of ["check", "check-circle-2"]) {
      icons.children.push({
        ...icons.children[0], id: name, name, componentKey: "shadcn:icon/" + name,
        vectorPaths: [{ data: name === "check" ? "M2 8L6 12L14 4" : "M1 8a7 7 0 1 0 14 0a7 7 0 1 0-14 0M5 8l2 2 4-4", windingRule: "NONZERO" }],
      });
    }
    const frame = screen.pages[0].children[0];
    const sets = componentSets.map(({ setId, setName }) => ({
      ...frame, id: setId, docId: library.id, name: setName, isComponentSet: true,
    }));
    library.pages.push({
      ...icons, id: "0:3", name: "Components",
      children: [...sets, { ...sets[0], id: "set:checkbox", name: "Checkbox" }],
    });
    frame.children = [{ ...frame, id: "1:2", name: "Título" }];
  });
  await button(page, "Abrir projeto").click();
}

test("browses library categories from Canvas and cancels without disturbing an inner layer", async ({ page }) => {
  await openContextProject(page);
  const chat = page.getByRole("region", { name: "Chat do Canvas" });
  const trigger = chat.getByRole("button", { name: /Seleção enviada ao agente/ });
  const attach = chat.getByRole("checkbox", { name: "Anexar" });
  const draft = chat.getByRole("textbox", { name: "Pedido ao agente" });
  const picker = page.getByRole("dialog", { name: "Selecionar contexto" });
  const search = picker.getByRole("combobox");
  const sidebar = page.getByRole("complementary", { name: /Arquivos Figma/ });
  await page.getByRole("tab", { name: /^Layers/ }).click();
  await sidebar.getByRole("button", { name: "Título", exact: true }).click();
  await page.getByRole("tab", { name: "Chat" }).click();
  await draft.fill("Revise o título");
  await attach.uncheck();
  await trigger.click();
  await expect(search).toBeFocused();
  await expect(picker.getByRole("treeitem", { selected: true })).toContainText("Título");
  await expect(picker.getByRole("treeitem", { name: /Button.*24 variantes/ })).toBeVisible();
  await expect(picker.getByRole("treeitem", { name: /Ícones/ })).toHaveAttribute("aria-expanded", "false");
  await search.fill("inexistente");
  await search.press("Enter");
  await expect(picker.getByRole("status")).toHaveText("Nenhum item encontrado");
  await button(picker, "Limpar busca").click();
  await picker.getByRole("treeitem", { name: /Formulários/ }).click();
  await expect(picker.getByRole("treeitem", { name: /Checkbox/ })).toBeVisible();
  await search.fill("button");
  await search.press("Escape");
  await expect(trigger).toBeFocused();
  await expect(trigger).toContainText("Camada · Título");
  await expect(attach).not.toBeChecked();
  await expect(draft).toHaveValue("Revise o título");
  await trigger.click();
  await picker.getByRole("treeitem", { name: /Button/ }).click();
  await expect(trigger).toContainText("Button");
  await expect(attach).toBeChecked();
  expect(await page.evaluate(() => window.prompts)).toEqual([]);
  expect(await page.pageErrors()).toEqual([]);
});

test("searches closed groups in Code, distinguishes icons and attaches only the chosen set", async ({ page }) => {
  await openContextProject(page);
  await button(page.getByRole("navigation", { name: "Áreas do projeto" }), "Code").click();
  const chat = page.getByRole("region", { name: "Chat de Code" });
  const trigger = chat.getByRole("button", { name: /Seleção enviada ao agente/ });
  const search = page.getByRole("combobox", { name: "Buscar em todos os arquivos" });
  await trigger.click();
  await search.fill("check");
  await expect(page.getByRole("treeitem")).toHaveText([
    /check.*Icons \(Lucide\)/, /Checkbox.*Components/, /check-circle-2.*Icons \(Lucide\)/,
  ]);
  await search.press("ArrowDown");
  await search.press("Enter");
  await expect(trigger).toContainText("Checkbox");
  await expect(button(chat, "Ver referência do Figma")).toBeVisible();
  await trigger.click();
  await search.fill("icone");
  await expect(page.getByRole("treeitem")).toHaveCount(5);
  await chat.getByRole("textbox", { name: "Pedido ao agente" }).click();
  await expect(search).toBeHidden();
  await expect(trigger).toContainText("Checkbox");
  const prompt = chat.getByRole("textbox", { name: "Pedido ao agente" });
  await page.evaluate(() => {
    window.replyHold = new Promise(resolve => { window.finishReply = resolve; });
  });
  await prompt.fill("Revise este componente");
  await prompt.press("Enter");
  await expect.poll(() => page.evaluate(() => window.prompts.at(-1))).toMatchObject({
    mode: "code", attachFrameDocId: "doc-lib", attachFrameNodeId: "set:checkbox",
  });
  await expect(trigger).toBeDisabled();
  await page.evaluate(() => window.finishReply());
  await expect(trigger).toBeEnabled();
  expect(await page.pageErrors()).toEqual([]);
});

test("keeps large context lists bounded and restores browsing after a search", async ({ page }) => {
  await page.evaluate(() => {
    const icons = window.projectDocuments.documents[0].pages[0].children;
    for (let i = 0; i < 300; i++) {
      icons.push({ ...icons[0], id: "extra:" + i, name: "icone-" + i, componentKey: "shadcn:icon/" + i });
    }
  });
  await openContextProject(page);
  await page.getByRole("button", { name: /Seleção enviada ao agente/ }).click();
  const picker = page.getByRole("dialog", { name: "Selecionar contexto" });
  await picker.getByRole("treeitem", { name: /Ícones/ }).click();
  const tree = picker.getByRole("tree");
  await tree.evaluate(element => { element.scrollTop = element.scrollHeight; });
  const last = tree.getByRole("treeitem", { name: "icone-299", exact: true });
  await expect(last).toBeInViewport();
  expect(await tree.getByRole("treeitem").count()).toBeLessThan(30);
  const search = picker.getByRole("combobox");
  for (const term of ["button", "search"]) {
    await search.fill(term);
    await expect(tree.getByRole("treeitem", { name: new RegExp(term, "i") })).toBeInViewport();
    await button(picker, "Limpar busca").click();
    await expect(last).toBeInViewport();
    await expect(search).toBeFocused();
  }
  await last.click();
  await expect(page.getByRole("button", { name: /Seleção enviada ao agente/ })).toContainText("icone-299");
});

test("offers guidance when no design is open and leaves the draft available", async ({ page }) => {
  await page.evaluate(() => { window.projectDocuments = { documents: [] }; });
  await button(page, "Abrir projeto").click();
  const chat = page.getByRole("region", { name: "Chat do Canvas" });
  const trigger = chat.getByRole("button", { name: /Seleção enviada ao agente/ });
  await trigger.click();
  await expect(page.getByText("Abra um arquivo .fig ou selecione uma camada no Canvas.")).toBeVisible();
  await page.getByRole("combobox", { name: "Buscar em todos os arquivos" }).press("Escape");
  await expect(trigger).toBeFocused();
  await expect(chat.getByRole("checkbox", { name: "Anexar" })).toBeDisabled();
  await expect(chat.getByRole("textbox", { name: "Pedido ao agente" })).toBeEditable();
});

test("an external shadcn change keeps draft CSS and takes effect on the next opening", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await page.getByRole("tab", { name: "Assets" }).click();
  const openTheme = button(page, "Tema shadcn").first();
  await openTheme.click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await openAdvanced(dialog);
  await dialog.getByRole("tab", { name: "Importar tweakcn CSS" }).click();
  const css = ":root { --background: #FFFFFF; --foreground: #777777; }";
  const draft = dialog.getByLabel("CSS do tema tweakcn ou shadcn");
  await draft.fill(css);
  await page.evaluate(() => window.emitCatalogUpdate({
    detectedShadcn: { uiAlias: "@/components/ui", base: "base", registries: [] },
  }));
  await button(dialog, "Ler CSS").click();
  await expect(dialog.getByRole("alert")).toContainText("Avisos de contraste WCAG");
  await expect(draft).toHaveValue(css);
  await button(dialog, "Cancelar").click();
  await button(page, "Descartar ajustes").click();
  await openTheme.click();
  await expect.poll(() => page.evaluate(() => window.previewShadcnThemeRequests?.at(-1)?.base)).toBe("base");
});

test("the main actions stay on screen with many collections", async ({ page }) => {
  await page.evaluate(() => {
    const [theme] = window.projectDocuments.variableCollections;
    window.projectDocuments.variableCollections = ["Typography", "Primitives", "Tokens", "Semantic Colors", "Espaçamentos e larguras"]
      .map((name, i) => ({ ...theme, id: `20:${i}`, name }));
  });
  await page.getByRole("button", { name: "Abrir projeto", exact: true }).click();
  const canvas = page.getByRole("region", { name: /Canvas editor/ });
  await expect(page.getByRole("complementary", { name: "Inspetor de propriedades" })).toBeVisible();
  const modes = canvas.getByRole("button", { name: "Modos de 5 coleções" });
  for (const action of [
    canvas.getByTitle("Exportar seleção ou frame como PNG, SVG ou PDF"), canvas.getByTitle(/^Salvar arquivo \.fig/),
    canvas.getByTitle(/^Copiar camada no formato Figma/), canvas.getByRole("button", { name: "Tema shadcn" }),
    canvas.getByRole("button", { name: /^\d+%$/ }), modes,
  ]) {
    await expect(action).toBeInViewport({ ratio: 1 });
  }

  await modes.click();
  const menu = canvas.getByRole("group", { name: "Modos das coleções" });
  await expect(menu.getByRole("combobox")).toHaveCount(5);
  await expect(menu.getByRole("combobox").first()).toBeInViewport({ ratio: 1 });
  await menu.getByLabel("Modo da coleção Semantic Colors").selectOption("10:11");
  expect(await page.evaluate(() => window.collectionModeRequests.at(-1).collectionId)).toBe("20:3");
  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
  await modes.click();
  await page.getByRole("complementary", { name: "Inspetor de propriedades" }).click({ position: { x: 5, y: 5 } });
  await expect(menu).toHaveCount(0);
});

test("components of the same name can be told apart in Assets", async ({ page }) => {
  await page.evaluate(() => {
    const { componentSets, documents } = window.projectDocuments;
    const button = componentSets.find((set) => set.setName === "Button");
    const screen = documents.find((doc) => doc.role === "screen");
    const [canvas] = screen.pages;
    canvas.children.push({ ...canvas.children[0], id: "30:1", name: "Button", children: [], isComponentSet: true });
    componentSets.push({ ...button, docId: screen.id, setId: "30:1", page: canvas.name, variants: [{ ...button.variants[0], symbolId: "30:2" }] });
  });
  await page.getByRole("button", { name: "Abrir projeto", exact: true }).click();
  await page.getByRole("tab", { name: "Assets" }).click();
  const sidebar = page.getByRole("complementary", { name: /Arquivos Figma/ });
  const insert = sidebar.getByRole("button", { name: /^Inserir Button \(/ });
  await expect(insert).toHaveCount(2);
  await expect(insert.first()).toHaveAccessibleName(/Biblioteca do arquivo\)$/);
  await sidebar.getByRole("searchbox").fill("button biblioteca do arquivo");
  await expect(insert).toHaveCount(1);
  await sidebar.getByRole("searchbox").fill("button");
  await sidebar.getByRole("button", { name: /^Mostrar Button .* no Canvas$/ }).click();
  await expect(page.getByRole("complementary", { name: "Inspetor de propriedades" }).getByText("Button", { exact: true }).first()).toBeVisible();
  await page.getByRole("tab", { name: "Layers" }).click();
  await expect(sidebar.getByRole("region", { name: "Camadas" }).locator('[aria-current="true"]')).toHaveText("Button");
});

test("the theme footer distinguishes one change and one layer from plural counts", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await page.getByRole("tab", { name: "Layers" }).click();
  await button(page.getByRole("complementary", { name: /Arquivos Figma/ }), "Login").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await dialog.getByRole("tab", { name: "Avançado" }).click();
  await dialog.getByText("Aparência", { exact: true }).click();
  await button(dialog, "Maia").click();
  await expect(dialog).toContainText("1 alteração no Canvas · 1 camada · 0 no perfil");
  const height = dialog.getByLabel("Altura média", { exact: true });
  await height.fill("41");
  await expect(dialog).toContainText("2 alterações no Canvas · 1 camada · 0 no perfil");
  await button(dialog, "Restaurar estilo").click();
  await height.fill("37");
  await expect(dialog).toContainText("1 alteração no Canvas · 0 camadas · 0 no perfil");
});

for (const base of ["radix", "base"]) {
  test(`select_compare_customize_save_reopen · ${base}`, async ({ page }) => {
    const errors = [];
    page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
    page.on("pageerror", (error) => errors.push(error.message));
    await page.evaluate(async (base) => {
      const { designSystems } = await window.__TAURI_INTERNALS__.invoke("get_workspace_state", {});
      const id = base === "base" ? "shadcn-base-ui" : "shadcn-ui";
      window.projectDocuments.designSystems = [{ ...designSystems[0], id, primitives: base + "-ui" }];
      window.projectDocuments.activeDesignSystemId = id;
    }, base);
    await button(page, "Abrir projeto").click();
    await page.getByRole("tab", { name: "Layers" }).click();
    await button(page.getByRole("complementary", { name: /Arquivos Figma/ }), "Login").click();
    const open = button(page, "Tema shadcn").first();
    const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
    const primary = dialog.getByText("Salvar", { exact: true });
    const apply = button(dialog, "Aplicar tema");
    const preview = () => page.evaluate(() => window.previewShadcnThemeRequests.at(-1));
    const workspace = () => page.evaluate(() => window.__TAURI_INTERNALS__.invoke("get_workspace_state", {}));
    const initial = await workspace();
    const checkLayout = async () => {
      for (const panel of [dialog, dialog.getByRole("tabpanel"), dialog.getByRole("region", { name: "Prévia do Canvas" })]) {
        expect(await panel.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
      }
      await expect(primary).toBeInViewport({ ratio: 1 });
      await expect(button(dialog, "Cancelar")).toBeInViewport({ ratio: 1 });
    };
    for (const action of ["cancel", "apply"]) {
      await page.evaluate((mode) => { document.documentElement.dataset.theme = mode; }, action === "cancel" ? "light" : "dark");
      await open.press("Enter");
      await expect(dialog).toContainText("Nenhuma alteração para aplicar");
      await expect(apply).toBeDisabled();
      await expect(primary).toHaveCSS("height", "36px");
      await page.keyboard.press("ArrowRight");
      await expect(dialog.getByRole("tab", { name: "Avançado" })).toHaveCSS("outline-style", "solid");
      await page.keyboard.press("ArrowLeft");
      await checkLayout();
      await button(dialog, "Nova").click();
      await button(dialog, "Verde").click();
      await button(dialog, "Atual").click();
      await expect(primary).toHaveCSS("height", "36px");
      await button(dialog, "Proposta").click();
      await expect(primary).toHaveCSS("height", "32px");
      await button(dialog, "Ver contraste da proposta").click();
      await button(dialog, "Usar #09090B em --primary-foreground · Claro").click();
      await expect(primary).toHaveCSS("color", "rgb(9, 9, 11)");
      await dialog.getByText("Aparência", { exact: true }).click();
      await dialog.getByLabel("Altura média", { exact: true }).fill("33");
      await expect(primary).toHaveCSS("height", "33px");
      await checkLayout();
      await dialog.getByRole("tab", { name: "Meus temas" }).click();
      const name = action === "cancel" ? "Primeira cópia" : "Verde compacto";
      await dialog.getByLabel("Nome da cópia").fill(name);
      await button(dialog, "Salvar cópia").click();
      await expect(button(dialog, name)).toBeVisible();
      const proposal = await preview();
      expect(proposal).toMatchObject({
        base, style: "nova", accentTheme: "green", metricOverrides: { sizeControlMd: 33 },
        css: ":root { --primary-foreground: #09090B; }", syncToCode: false,
      });
      const review = button(dialog, "Revisar alterações");
      await expect(review).toBeInViewport({ ratio: 1 });
      await review.press("Enter");
      await expect(dialog).toContainText("32px → 33px");
      await expect(dialog).not.toContainText("→ undefined");
      await expect(apply).toBeInViewport({ ratio: 1 });
      await checkLayout();
      expect(await workspace()).toEqual(initial);
      expect(await page.evaluate(() => window.applyShadcnThemeRequests ?? [])).toEqual([]);
      if (action === "cancel") {
        const catalog = () => page.evaluate(() => window.__TAURI_INTERNALS__.invoke("list_saved_shadcn_themes", {}));
        const saved = await catalog();
        await page.keyboard.press("Escape");
        await button(dialog, "Descartar ajustes").click();
        await expect(dialog).toBeHidden();
        expect(await workspace()).toEqual(initial);
        expect(await catalog()).toEqual(saved);
        expect(await page.evaluate(() => window.applyShadcnThemeRequests ?? [])).toEqual([]);
      } else {
        await apply.press("Enter");
        await expect(dialog).toBeHidden();
        expect(await page.evaluate(() => window.applyShadcnThemeRequests)).toEqual([proposal]);
      }
    }
    await open.click();
    await expect(dialog).toContainText("Nenhuma alteração para aplicar");
    await expect(apply).toBeDisabled();
    expect(await preview()).toMatchObject({ base, style: "nova", edits: [], syncToCode: false });
    await button(dialog, "Claro").click();
    for (const mode of ["Atual", "Proposta"]) {
      await button(dialog, mode).click();
      await expect(primary).toHaveCSS("height", "33px");
      await expect(primary).toHaveCSS("background-color", "rgb(22, 163, 74)");
      await expect(primary).toHaveCSS("color", "rgb(9, 9, 11)");
    }
    await dialog.getByRole("tab", { name: "Meus temas" }).click();
    await expect(button(dialog, "Primeira cópia")).toBeVisible();
    await expect(button(dialog, "Verde compacto")).toBeVisible();
    await dialog.getByRole("tab", { name: "Avançado" }).click();
    await dialog.getByText("Aparência", { exact: true }).click();
    await dialog.getByLabel("Altura pequena", { exact: true }).fill("35");
    await expect(dialog.getByLabel("Altura pequena", { exact: true })).toHaveAccessibleDescription(/crescente/);
    await expect(dialog.getByLabel("Altura média", { exact: true })).toHaveValue("33");
    await page.keyboard.press("Escape");
    await button(dialog, "Descartar ajustes").click();
    await expect(dialog).toBeHidden();
    expect(errors).toEqual([]);
  });
}

test("theme studio previews edits and waits for explicit disk sync", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await page.getByRole("tab", { name: "Assets" }).click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await openAdvanced(dialog);
  await expect(dialog.getByText("Contraste WCAG · pares avaliados")).toBeVisible();
  await expect(dialog.getByLabel("Sincronizar com o código do projeto")).not.toBeChecked();
  await dialog.getByLabel("Inverter luminosidade", { exact: false }).check();
  await dialog.getByLabel("Croma", { exact: true }).press("ArrowRight");
  await dialog.getByLabel("Fonte", { exact: true }).selectOption("Georgia");
  await expect(dialog.getByRole("group", { name: "Amostra do Canvas" })).toHaveCSS("font-family", /Georgia/);
  await expect(dialog.getByLabel("Fonte", { exact: true }).getByRole("option", { name: "Atual da biblioteca" })).toHaveCount(1);
  await dialog.getByLabel("Sombras", { exact: true }).selectOption("1");
  await expect(dialog.getByRole("group", { name: "Amostra do Canvas" })).toHaveCSS("box-shadow", /2px 6px/);
  await dialog.getByLabel("Sombras", { exact: true }).selectOption("3");
  await button(dialog, "Revisar alterações").click();
  await button(dialog, "Aplicar tema").click();
  const [input] = await page.evaluate(() => window.applyShadcnThemeRequests);
  expect(input).toMatchObject({ syncToCode: false, font: "Georgia", shadow: 3 });
  expect(input.css).toMatch(/:root .*oklch.*\n\.dark .*oklch/);
  await expect(dialog).toBeHidden();
  await button(page, "Tema shadcn").first().click();
  await expect(dialog).toContainText("Nenhuma alteração para aplicar");
  const card = dialog.getByRole("group", { name: "Amostra do Canvas" });
  for (const view of ["Atual", "Proposta"]) {
    await button(dialog, view).click();
    await expect(card).toHaveCSS("font-family", /Georgia/);
    await expect(card).toHaveCSS("box-shadow", /6px 18px/);
  }
});

test("the same palette renders the native kit geometry in light and dark", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await openAdvanced(dialog);
  await button(dialog, "Cinza").click();
  await button(dialog, "Verde").click();
  const primary = dialog.getByText("Salvar", { exact: true });
  const sample = dialog.getByRole("group", { name: "Amostra do Canvas" });
  const style = async (name) => {
    await dialog.getByRole("button", { name: new RegExp("^" + name, "i") }).click();
    await expect(dialog.getByText("Prévia ao vivo", { exact: true })).toBeVisible();
  };
  for (const mode of ["light", "dark"]) {
    await page.evaluate((value) => { document.documentElement.dataset.theme = value; }, mode);
    await button(dialog, mode === "light" ? "Claro" : "Escuro").click();
    const heights = {};
    const crops = new Set();
    const colors = new Set();
    for (const [name, expected] of Object.entries(themeSample.styles)) {
      await style(name);
      heights[name] = await primary.evaluate((element) => element.offsetHeight);
      colors.add(await primary.evaluate((element) => getComputedStyle(element).backgroundColor));
      await expect(primary).toHaveCSS("border-radius", expected.radiusControl + "px");
      await expect(primary).toHaveCSS("padding-left", expected.spacingControlX + "px");
      await expect(primary).toHaveCSS("padding-top", expected.spacingControlY + "px");
      await expect(sample).toHaveCSS("padding-left", expected.spacingCard + "px");
      await expect(sample).toHaveCSS("border-radius", expected.radiusCard + "px");
      await expect(sample).toHaveCSS("gap", expected.spacingGap + "px");
      await expect(sample.getByText("Ativo")).toHaveCSS("border-radius", expected.radiusBadge + "px");
      await expect(sample).toHaveCSS("font-family", new RegExp(expected.fontSans));
      expect(await sample.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
      crops.add((await sample.screenshot()).toString("base64"));
    }
    const { vega, nova, maia, mira } = heights;
    expect([vega, nova, maia, mira]).toEqual([36, 32, 40, 28]);
    expect([...colors]).toEqual([mode === "light" ? "rgb(22, 163, 74)" : "rgb(34, 197, 94)"]);
    expect(crops.size).toBe(8);
  }
  const radius = dialog.getByLabel("Raio de borda");
  await style("vega");
  for (const [origin, px] of [["current", 8], ["custom", 0], ["custom", 16], ["style", 8]]) {
    const value = origin === "custom" ? px / 16 + "rem" : origin;
    if (value !== "current") await radius.selectOption(value);
    await style("lyra");
    await expect(radius).toBeDisabled();
    await expect(primary).toHaveCSS("border-radius", "0px");
    await style("vega");
    await expect(radius).toHaveValue(value);
    await expect(primary).toHaveCSS("border-radius", px + "px");
    await expect(sample).toHaveCSS("border-radius", (origin !== "custom" ? 12 : px ? px + 2 : 0) + "px");
  }
});

test("requires a fresh review before applying changes in another document", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await openAdvanced(dialog);
  await button(dialog, "Verde").click();
  await button(dialog, "Revisar alterações").click({ timeout: 3000 });
  await expect(dialog).toContainText("Biblioteca.ds.fig");
  await button(dialog, "Azul").click();
  await button(dialog, "Revisar alterações").click();
  await page.evaluate(() => { window.staleTheme = true; });
  await button(dialog, "Aplicar tema").click();
  await expect(dialog.getByRole("alert")).toContainText("O tema mudou");
  await button(dialog, "Atualizar revisão").click();
  await expect(button(dialog, "Azul")).toHaveAttribute("aria-pressed", "true");
  await button(dialog, "Revisar alterações").click();
  await button(dialog, "Aplicar tema").click();
  await expect(dialog).toBeHidden();
  expect(await page.evaluate(() => window.applyShadcnThemeRequests)).toMatchObject([{ accentTheme: "blue" }]);
});

test("preset fields reach the draft only once and remain editable", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await openAdvanced(dialog);
  const input = dialog.getByLabel(/URL ou flags/);
  await input.fill("?style=nova&theme=blue&radius=0.75rem&iconLibrary=tabler&baseColor=slate");
  await button(dialog, "Ler preset").click({ timeout: 3000 });
  await expect(dialog.getByRole("button", { name: /Nova/ })).toHaveAttribute("aria-pressed", "false");
  await button(dialog, "Incorporar").click();
  await expect(input).toHaveValue("");
  await expect(dialog.getByRole("button", { name: /Nova/ })).toHaveAttribute("aria-pressed", "true");
  await expect(dialog.getByLabel("Biblioteca de ícones")).toHaveValue("tabler");
  await expect(dialog.getByLabel("Raio de borda")).toHaveValue("0.75rem");
  await expect(button(dialog, "Azul")).toHaveAttribute("aria-pressed", "true");
  await expect(button(dialog, "Ardósia")).toHaveAttribute("aria-pressed", "true");
  await input.fill("--style lyra --theme blue");
  await button(dialog, "Ler preset").click();
  await button(dialog, "Incorporar").click();
  await expect(dialog.getByLabel("Raio de borda")).toBeDisabled();
  await dialog.getByRole("button", { name: /Maia/ }).click();
  await button(dialog, "Revisar alterações").click();
  await button(dialog, "Aplicar tema").click();
  const [applied] = await page.evaluate(() => window.applyShadcnThemeRequests);
  expect(applied).toMatchObject({ style: "maia", radius: "0.75rem", accentTheme: "blue", iconLibrary: "tabler" });
  expect(applied.presetText).toBeUndefined();
});

test("invalid or delayed imports cannot authorize stale preview, copy or apply", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  const open = button(page, "Tema shadcn").first();
  await open.click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await openAdvanced(dialog);
  await dialog.getByLabel("Croma", { exact: true }).press("ArrowRight");
  await dialog.getByLabel("Fonte", { exact: true }).selectOption("Georgia");
  await dialog.getByLabel("Sombras", { exact: true }).selectOption("3");
  await button(dialog, "Revisar alterações").click();
  const before = await page.evaluate(() => window.previewShadcnThemeRequests.at(-1));
  const tab = dialog.getByRole("tab", { name: "Importar tweakcn CSS" });
  await tab.click();
  const css = dialog.getByLabel("CSS do tema tweakcn ou shadcn");
  const sample = dialog.getByRole("group", { name: "Amostra do Canvas" });
  const read = button(dialog, "Ler CSS");
  await css.fill(":root { --not-a-color: #123; }");
  await expect(button(dialog, "Copiar CSS")).toBeDisabled();
  await expect(sample).toBeHidden();
  await read.click();
  await expect(dialog.getByRole("alert")).toContainText("compatível");
  await expect(button(dialog, "Aplicar tema")).toBeDisabled();
  await css.fill(":root { --primary: #123456; }");
  const delayed = await holdAnswer(page, "parse_shadcn_theme_import");
  await read.click();
  await delayed.held();
  await css.fill(":root { --primary: invalid; }");
  await read.click();
  await expect(dialog.getByRole("alert")).toContainText("inválida");
  await delayed.release();
  await expect(sample).toBeHidden();
  await expect(button(dialog, "Incorporar")).toHaveCount(0);
  await button(dialog, "Cancelar importação").click();
  await expect(button(dialog, "Revisar alterações")).toBeEnabled();
  await expect.poll(() => page.evaluate(() => window.previewShadcnThemeRequests.at(-1))).toEqual(before);
  await css.fill(":root { --primary: #123456; }");
  const closed = await holdAnswer(page, "parse_shadcn_theme_import");
  await read.click();
  await closed.held();
  await button(dialog, "Cancelar").click();
  await button(page, "Descartar ajustes").click();
  await open.click();
  await openAdvanced(dialog);
  await tab.click();
  await css.fill(":root { --not-a-color: #123; }");
  await read.click();
  await expect(dialog.getByRole("alert")).toContainText("compatível");
  await closed.release();
  await expect(sample).toBeHidden();
  await expect(button(dialog, "Copiar CSS")).toBeDisabled();
  await expect(button(dialog, "Aplicar tema")).toBeDisabled();
});

test("replacing with partial CSS discloses completed values and uses only the resolved declarations", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await openAdvanced(dialog);
  await dialog.getByLabel("Fonte", { exact: true }).selectOption("Georgia");
  await dialog.getByRole("tab", { name: "Importar tweakcn CSS" }).click();
  const css = dialog.getByLabel("CSS do tema tweakcn ou shadcn");
  await css.fill(":root { --primary: #123456; /* draft */ }");
  await button(dialog, "Ler CSS").click();
  await expect(dialog.getByLabel("Mesclar")).toBeChecked();
  await dialog.getByLabel("Substituir").check();
  await expect(dialog).toContainText("Estilo · vega");
  await dialog.getByText("Cores completadas").click({ timeout: 2000 });
  await expect(dialog).toContainText("Escuro · --primary → #FAFAFA");
  await expect(button(dialog, "Copiar CSS")).toBeDisabled();
  await button(dialog, "Incorporar").click();
  await expect(css).toHaveValue("");
  await expect(dialog.getByLabel("Fonte", { exact: true })).toHaveValue("style");
  await button(dialog, "Revisar alterações").click();
  await button(dialog, "Aplicar tema").click();
  const [input] = await page.evaluate(() => window.applyShadcnThemeRequests);
  expect(input.edits).toContain("replace");
  expect(input.css).toBe(":root { --primary: #123456; }");
});

test("canceling a valid import waits for the draft color before resuming continuous opacity edits", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await openAdvanced(dialog);
  await button(dialog, "Cinza").click();
  await button(dialog, "Verde").click();
  await button(dialog, "Claro").click();
  const primary = dialog.getByText("Salvar", { exact: true });
  await expect(primary).toHaveCSS("background-color", "rgb(22, 163, 74)");
  await dialog.getByLabel(/URL ou flags/).fill("--style lyra --theme blue");
  await button(dialog, "Ler preset").click();
  await expect(button(dialog, "Incorporar")).toBeEnabled();
  await expect(primary).not.toHaveCSS("background-color", "rgb(22, 163, 74)");

  const restored = await holdAnswer(page, "preview_shadcn_theme");
  await button(dialog, "Cancelar importação").click();
  await restored.held();
  const opacity = dialog.getByLabel("Opacidade", { exact: true });
  await expect(opacity).toBeHidden({ timeout: 1000 });
  await restored.release();
  await expect(primary).toHaveCSS("background-color", "rgb(22, 163, 74)");
  const editing = await holdAnswer(page, "preview_shadcn_theme");
  await opacity.press("ArrowLeft");
  await editing.held();
  await expect(opacity).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(opacity).toHaveValue("0.98");
  await editing.release();
  await button(dialog, "Revisar alterações").click();
  await button(dialog, "Aplicar tema").click();
  const [applied] = await page.evaluate(() => window.applyShadcnThemeRequests);
  expect(applied.css).toBe(":root { --primary: oklch(0.6271 0.1699 149.21 / 0.98); }");
});

test("theme selectors keep keyboard focus while awaiting updated colors", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await openAdvanced(dialog);
  const opacity = dialog.getByLabel("Opacidade", { exact: true });
  await expect(opacity).toBeVisible();
  for (const [name, value] of [["Fonte", "Georgia"], ["Sombras", "3"]]) {
    const selector = dialog.getByLabel(name, { exact: true });
    const pending = await holdAnswer(page, "preview_shadcn_theme");
    await selector.focus();
    await selector.selectOption(await selector.inputValue() === "light" ? "dark" : value);
    await pending.held();
    await expect(selector).toBeFocused({ timeout: 1000 });
    await expect(selector).toBeVisible();
    await expect(opacity).toBeHidden();
    await pending.release();
    await expect(opacity).toBeVisible();
    await expect(selector).toBeFocused();
  }
  const mode = dialog.getByLabel("Modo de edição da cor");
  const before = await page.evaluate(() => window.previewShadcnThemeRequests);
  await mode.focus();
  await mode.selectOption("light");
  await expect(mode).toBeFocused();
  await expect(opacity).toBeVisible();
  await expect(button(dialog, "Claro")).toHaveAttribute("aria-pressed", "true");
  expect(await page.evaluate(() => window.previewShadcnThemeRequests)).toEqual(before);
});

test("reviews only the changed code files and keeps site mode independent", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await button(page, "Tema shadcn").first().click();
  await openAdvanced(dialog);
  const sync = dialog.getByLabel("Sincronizar com o código do projeto");
  await sync.check();
  await button(dialog, "Azul").click();
  await button(dialog, "Revisar alterações").click();
  await expect(dialog).toContainText(".figmify/design-systems.json", { timeout: 3000 });
  await expect(dialog).toContainText("src/styles/theme.css");
  await expect(dialog).not.toContainText("index.html");
  await expect(dialog).toContainText("Desfazer no Canvas não reverte os arquivos");
  await button(dialog, "Cancelar").click();
  await button(page, "Descartar ajustes").click();
  expect(await page.evaluate(() => window.applyShadcnThemeRequests ?? [])).toEqual([]);
  await button(page, "Tema shadcn").first().click();
  await openAdvanced(dialog);
  await sync.check();
  await dialog.getByLabel("Modo inicial do site").selectOption("light");
  await button(dialog, "Revisar alterações").click();
  await expect(dialog).toContainText("index.html");
  await expect(dialog).not.toContainText("src/styles/theme.css");
  await expect(dialog).not.toContainText("components.json");
  await button(dialog, "Aplicar tema").click();
  await expect(dialog).toBeHidden();
  const [sent] = await page.evaluate(() => window.applyShadcnThemeRequests);
  expect(sent).toMatchObject({ siteMode: "light", syncToCode: true });
  expect(sent.activeColorMode).toBeUndefined();
});

test("an ambiguous code target still allows copying CSS and applying on Canvas", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await page.evaluate(() => { window.ambiguousThemeTarget = true; });
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await openAdvanced(dialog);
  await button(dialog, "Verde").click();
  await dialog.getByLabel("Sincronizar com o código do projeto").check();
  await expect(dialog).toContainText("Não foi possível confirmar a importação", { timeout: 3000 });
  await expect(button(dialog, "Aplicar tema")).toBeDisabled();
  await expect(button(dialog, "Copiar CSS")).toBeEnabled();
  await button(dialog, "Manter apenas no Canvas").click();
  await button(dialog, "Revisar alterações").click();
  await button(dialog, "Aplicar tema").click();
  await expect(dialog).toBeHidden();
  expect(await page.evaluate(() => window.applyShadcnThemeRequests)).toMatchObject([{ syncToCode: false }]);
});

test("gallery_keeps_color_and_restores_selection", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await page.getByRole("tab", { name: "Assets" }).click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  const gallery = dialog.getByRole("tab", { name: "Temas prontos" });
  await expect(gallery).toHaveAttribute("aria-selected", "true", { timeout: 2500 });
  await expect(button(dialog, "Tema atual")).toHaveAttribute("aria-pressed", "true");
  await expect(button(dialog, "Restaurar tema")).toBeInViewport({ ratio: 1 });
  await expect(dialog.getByRole("tab", { name: "Importar tweakcn CSS" })).toHaveCount(0);
  const primary = dialog.getByText("Salvar", { exact: true });
  await expect(primary).toBeInViewport({ ratio: 1 });
  await expect(button(dialog, "Aplicar tema")).toBeDisabled();
  const requests = () => page.evaluate(() => window.previewShadcnThemeRequests);
  expect(await requests()).toHaveLength(1);
  await button(dialog, "Claro").click();
  await button(dialog, "Vega").click();
  await expect(primary).toHaveCSS("height", "36px");
  await expect(primary).toHaveCSS("background-color", "rgb(22, 163, 74)");
  await expect(primary).toHaveCSS("color", "rgb(9, 9, 11)");
  await dialog.getByLabel("Manter minha cor ao trocar de tema").check();
  await button(dialog, "Nova").click();
  await expect(primary).toHaveCSS("height", "32px");
  await expect(primary).toHaveCSS("background-color", "rgb(22, 163, 74)");
  await expect(primary).toHaveCSS("color", "rgb(9, 9, 11)");
  await expect(dialog).toContainText("Personalizado");
  const proposed = await requests();
  await button(dialog, "Verde").click();
  await expect(primary).toHaveCSS("color", "rgb(9, 9, 11)");
  await button(dialog, "Atual").click();
  await expect(primary).toHaveCSS("height", "36px");
  await button(dialog, "Proposta").click();
  await expect(primary).toHaveCSS("height", "32px");
  await button(dialog, "Escuro").click();
  await expect(primary).toHaveCSS("background-color", "rgb(34, 197, 94)");
  await expect(primary).toHaveCSS("color", "rgb(9, 9, 11)");
  await button(dialog, "Atual").click();
  await dialog.getByRole("tab", { name: "Avançado" }).click();
  await dialog.getByLabel("Modo das telas").scrollIntoViewIfNeeded();
  await expect(primary).toBeInViewport({ ratio: 1 });
  await expect(button(dialog, "Revisar alterações")).toBeInViewport({ ratio: 1 });
  await gallery.click();
  expect(await requests()).toEqual(proposed);
  await button(dialog, "Restaurar tema").click();
  await expect(primary).toHaveCSS("height", "32px");
  await expect(primary).toHaveCSS("background-color", "rgb(59, 130, 246)");
  await button(dialog, "Rosa").click();
  await button(dialog, "Maia").click();
  await button(dialog, "Voltar").click();
  await expect(button(dialog, "Nova")).toHaveAttribute("aria-pressed", "true");
  await button(dialog, "Maia").click();
  await button(dialog, "Usar novo tema").click();
  await expect(primary).toHaveCSS("height", "40px");
  await expect(primary).toHaveCSS("color", "rgb(9, 9, 11)");
  await button(dialog, "Tema atual").click();
  await button(dialog, "Cancelar").click();
  await button(page, "Descartar ajustes").click();
  expect(await page.evaluate(() => window.applyShadcnThemeRequests ?? [])).toEqual([]);
  await button(page.getByRole("navigation", { name: "Ferramentas de Canvas & IR" }), "Tokens").click();
  await button(page, "Tema shadcn").first().click();
  await expect(gallery).toHaveAttribute("aria-selected", "true");
  await expect(button(dialog, "Tema atual")).toHaveAttribute("aria-pressed", "true");
});

test("keeping the default accent preserves the original pair across base changes", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  const primary = dialog.getByText("Salvar", { exact: true });
  await button(dialog, "Padrão").click();
  await dialog.getByLabel("Manter minha cor ao trocar de tema").check();
  await button(dialog, "Vega").click();
  await button(dialog, "Manter ajustes").click();
  await button(dialog, "Claro").click();
  await expect(primary).toHaveCSS("background-color", "rgb(24, 24, 27)");
  await expect(primary).toHaveCSS("color", "rgb(250, 250, 250)");
  await button(dialog, "Escuro").click();
  await expect(primary).toHaveCSS("background-color", "rgb(250, 250, 250)");
  await expect(primary).toHaveCSS("color", "rgb(24, 24, 27)");
});

test("keeping a suggested accent on return to current retains both foregrounds", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  const primary = dialog.getByText("Salvar", { exact: true });
  await button(dialog, "Vega").click();
  await dialog.getByLabel("Manter minha cor ao trocar de tema").check();
  await button(dialog, "Tema atual").click();
  await expect(button(dialog, "Tema atual")).toHaveAttribute("aria-pressed", "true");
  await button(dialog, "Claro").click();
  await expect(primary).toHaveCSS("background-color", "rgb(22, 163, 74)");
  await expect(primary).toHaveCSS("color", "rgb(9, 9, 11)");
  await button(dialog, "Escuro").click();
  await expect(primary).toHaveCSS("background-color", "rgb(34, 197, 94)");
  await expect(primary).toHaveCSS("color", "rgb(9, 9, 11)");
});

test("advanced_edits_survive_navigation", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await page.evaluate(() => { window.appliedThemeFont = "Missing Fixture Family"; });
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await dialog.getByRole("tab", { name: "Avançado" }).click();
  await expect(dialog.getByText(/Missing Fixture Family indisponível/)).toBeVisible();
  await dialog.getByText("Aparência", { exact: true }).click();
  const md = dialog.getByLabel("Altura média", { exact: true });
  await md.fill("41");
  await expect(md).toHaveAccessibleDescription(/crescente/);
  await expect(button(dialog, "Aplicar tema")).toBeDisabled();
  await expect(dialog.getByText("Prévia ao vivo")).toBeHidden();
  await md.fill("38");
  await expect(dialog.getByText("Salvar", { exact: true })).toHaveCSS("height", "38px");
  await dialog.getByText("Cores", { exact: true }).click();
  await button(dialog, "Claro").click();
  await dialog.getByLabel(/Inverter luminosidade/).check();
  await dialog.getByLabel("Opacidade", { exact: true }).press("ArrowLeft");
  await button(dialog, "Verde").click();
  await expect(dialog.getByText(/prevalecem sobre a paleta/)).toBeVisible();
  await button(dialog, "Escuro").click();
  await expect(dialog.getByLabel("Opacidade", { exact: true })).toHaveValue("0.99");
  await button(dialog, "Restaurar modo Escuro").click();
  const token = dialog.getByLabel("Cor semântica");
  for (const [value, name] of [["--sidebar", "Barra lateral"], ["--destructive", "Erro"], ["--ring", "Foco"], ["--chart-1", "Gráfico"]]) {
    await token.selectOption(value);
    await expect(dialog.getByRole("group", { name, exact: true })).toBeVisible();
  }
  await dialog.getByRole("tab", { name: "Temas prontos" }).click();
  await dialog.getByRole("tab", { name: "Avançado" }).click();
  await expect(token).toHaveValue("--chart-1");
  await expect(md).toHaveValue("38");
  await button(dialog, "Revisar alterações").click();
  await expect(dialog).toContainText("--size-control-md");
  await button(dialog, "Aplicar tema").click();
  await expect(dialog).toBeHidden();
  const [sent] = await page.evaluate(() => window.applyShadcnThemeRequests);
  expect(sent.metricOverrides).toEqual({ sizeControlMd: 38 });
  expect(sent.css).toMatch(/^:root .*--primary: oklch.*0\.99.*}$/);
  expect(sent.activeColorMode).toBeUndefined();
});

test("keyboard_stays_in_theme_dialog", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  const open = button(page, "Tema shadcn").first();
  await open.click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  const first = dialog.getByRole("button", { name: /Fechar diálogo/ });
  const last = button(dialog, "Cancelar");
  const gallery = dialog.getByRole("tab", { name: "Temas prontos" });
  await expect(gallery).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(first).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(last).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(first).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("ArrowRight");
  await expect(dialog.getByRole("tab", { name: "Avançado" })).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await button(dialog, "Verde").click();
  await page.keyboard.press("Escape");
  await expect(button(dialog, "Continuar editando")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(button(dialog, "Verde")).toBeFocused();
  await page.mouse.click(2, 2);
  await button(dialog, "Descartar ajustes").click();
  await expect(open).toBeFocused();
  await open.click();
  await expect(gallery).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(open).toBeFocused();
});

test("applying a theme locks the modal and an old answer cannot replace another project", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  const open = button(page, "Tema shadcn").first();
  await open.click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await button(dialog, "Verde").click();
  await button(dialog, "Revisar alterações").click();
  const answer = await holdAnswer(page, "apply_shadcn_theme");
  await button(dialog, "Aplicar tema").dblclick();
  await answer.held();
  await page.keyboard.press("Escape");
  await page.mouse.click(2, 2);
  await expect(button(dialog, "Aplicando…")).toBeDisabled();
  expect(await page.evaluate(() => window.applyShadcnThemeRequests)).toHaveLength(1);
  await page.evaluate(() => window.emitWorkspaceUpdate({ targetRepoPath: "/projects/Outro" }));
  await expect(dialog).toBeHidden();
  await answer.release();
  await expect(page.getByText(/Tema shadcn .* aplicado/)).toHaveCount(0);
  await expect(dialog).toBeHidden();
});

test("an external document update invalidates the reviewed theme without replacing pending edits", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await button(dialog, "Rosa").click();
  await button(dialog, "Revisar alterações").click();
  await expect(button(dialog, "Aplicar tema")).toBeEnabled();
  const delayed = await holdAnswer(page, "preview_shadcn_theme");
  await page.evaluate(() => window.emitWorkspaceUpdate({}));
  await delayed.held();
  await expect(button(dialog, "Aplicar tema")).toBeDisabled();
  await delayed.release();
  await expect(button(dialog, "Rosa")).toHaveAttribute("aria-pressed", "true");
  await expect(button(dialog, "Revisar alterações")).toBeEnabled();
  await expect.poll(() => page.evaluate(() => window.previewShadcnThemeRequests.at(-1)?.accentTheme)).toBe("rose");
});

test("native close confirms pending theme edits and blocks while applying", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await button(dialog, "Verde").click();
  await page.evaluate(() => window.requestClose());
  expect(await page.evaluate(() => window.windowDestroyed)).toBe(false);
  expect(await page.evaluate(() => window.confirmRequests.at(-1)?.message)).toMatch(/tema shadcn/i);
  await expect(button(dialog, "Verde")).toHaveAttribute("aria-pressed", "true");
  await button(dialog, "Revisar alterações").click();
  const delayed = await holdAnswer(page, "apply_shadcn_theme");
  await button(dialog, "Aplicar tema").click();
  await delayed.held();
  await page.evaluate(() => { window.confirmAnswer = true; return window.requestClose(); });
  expect(await page.evaluate(() => window.windowDestroyed)).toBe(false);
  expect(await page.evaluate(() => window.confirmRequests.length)).toBe(1);
  await delayed.release();
  await expect(dialog).toBeHidden();
  await page.evaluate(() => window.requestClose());
  expect(await page.evaluate(() => window.windowDestroyed)).toBe(true);
});

test("invalid density after switching style shows the new style limits", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await dialog.getByRole("tab", { name: "Avançado" }).click();
  await dialog.getByText("Aparência", { exact: true }).click();
  const md = dialog.getByLabel("Altura média", { exact: true });
  await md.fill("38");
  await expect(dialog.getByText("Salvar", { exact: true })).toHaveCSS("height", "38px");
  await button(dialog, "Nova").click();
  await expect(md).toHaveAccessibleDescription(/crescente/);
  await expect(dialog.getByLabel("Altura pequena", { exact: true })).toHaveValue("28");
  await expect(dialog.getByLabel("Altura grande", { exact: true })).toHaveValue("36");
  await expect(md).toHaveValue("38");
  await md.fill("33");
  await expect(dialog.getByText("Salvar", { exact: true })).toHaveCSS("height", "33px");
});

test("contrast_fix_only_changes_failing_mode", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await button(dialog, "Nova").click();
  await button(dialog, "Verde").click();
  const report = button(dialog, "Ver contraste da proposta");
  await expect(report).toBeInViewport({ ratio: 1 });
  await expect(report).toContainText("Botão principal · Claro · 3,30∶1");
  await report.click();
  const table = dialog.getByRole("table");
  await expect(table.getByRole("cell")).toHaveCount(22);
  await expect(table).toContainText("8,73∶1");
  const fix = button(table, "Usar #09090B em --primary-foreground · Claro");
  await expect(fix).toContainText("6,04∶1");
  await fix.click();
  await expect(button(dialog, "Claro")).toHaveAttribute("aria-pressed", "true");
  await expect(report).toContainText("22 pares");
  await expect(table).toContainText("6,04∶1");
  await expect(table).toContainText("8,73∶1");
  await expect(dialog.getByText("Salvar", { exact: true })).toHaveCSS("background-color", "rgb(22, 163, 74)");
  await expect.poll(() => page.evaluate(() => window.previewShadcnThemeRequests.at(-1).css)).toBe(":root { --primary-foreground: #09090B; }");
  const undo = button(table, "Desfazer correção de --primary-foreground · Claro");
  await expect(undo).toBeInViewport({ ratio: 1 });
  await expect(undo).toBeFocused();
  await undo.click();
  await expect(fix).toBeFocused();
  expect(await page.evaluate(() => window.previewShadcnThemeRequests.at(-1).css)).toBeUndefined();
  expect(await page.evaluate(() => window.applyShadcnThemeRequests ?? [])).toEqual([]);
});

test("contrast keeps imported failures reviewable and offers manual editing when neither text works", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await openAdvanced(dialog);
  await dialog.getByRole("tab", { name: "Importar tweakcn CSS" }).click();
  const css = ":root { --foreground: #777777; --ring: #FFFFFF; --input: #FFFFFF; }\n.dark { --primary: #777777; --primary-foreground: #FFFFFF; --card-foreground: #18181B; }";
  await dialog.getByLabel("CSS do tema tweakcn ou shadcn").fill(css);
  await button(dialog, "Ler CSS").click();
  await expect(dialog.getByRole("alert")).toContainText("Avisos de contraste WCAG (5)");
  const table = dialog.getByRole("table");
  await expect(table.getByRole("button")).toHaveCount(0);
  await button(dialog, "Incorporar").click();
  const fix = button(table, "Usar #FFFFFF em --card-foreground · Escuro");
  await expect(fix).toBeVisible();
  const request = () => page.evaluate(() => window.previewShadcnThemeRequests.at(-1).css);
  expect(await request()).toBe(css);
  await fix.click();
  await expect(dialog.getByRole("alert")).toContainText("Avisos de contraste WCAG (4)");
  expect(await request()).toBe(css.replace("#18181B", "#FFFFFF"));
  await button(table, "Desfazer correção de --card-foreground · Escuro").click();
  await expect(fix).toBeVisible();
  expect(await request()).toBe(css);
  await button(table, "Editar --primary para --primary-foreground · Escuro").click();
  await expect(dialog.getByLabel("Cor semântica")).toBeFocused();
  await expect(dialog.getByLabel("Cor semântica")).toHaveValue("--primary");
  await expect(dialog.getByLabel("Modo de edição da cor")).toHaveValue("dark");
  await button(table, "Editar --ring · Claro").click();
  await expect(dialog.getByLabel("Cor semântica")).toHaveValue("--ring");
  await expect(dialog.getByLabel("Modo de edição da cor")).toHaveValue("light");
  await expect(button(dialog, "Revisar alterações")).toBeEnabled();
  expect(await page.evaluate(() => window.applyShadcnThemeRequests ?? [])).toEqual([]);
});

test("transparent theme backgrounds have the same white backing in both editor themes", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await page.evaluate(() => { window.shadcnSample.lightTokens["--background"] = "#00000080"; });
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await button(dialog, "Claro").click();
  await button(dialog, "Nova").click();
  const sample = dialog.getByRole("group", { name: "Amostra do Canvas" }).locator("..");
  const miniature = button(dialog, "Nova").locator("span[aria-hidden]").first();
  for (const theme of ["dark", "light"]) {
    await page.evaluate((value) => { document.documentElement.dataset.theme = value; }, theme);
    for (const surface of [sample, miniature]) {
      const image = await surface.screenshot();
      expect(await readPixels(page, image.toString("base64"), [[.05, .5]])).toEqual(["128,128,128"]);
    }
  }
});

test("contrast follows the pixels of transparent buttons painted on a black card", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await page.evaluate(() => Object.assign(window.shadcnSample.lightTokens, {
    "--background": "#FFFFFF", "--card": "#000000", "--card-foreground": "#FFFFFF",
    "--primary": "#00000000", "--primary-foreground": "#FFFFFF",
    "--secondary": "#FFFFFF00", "--secondary-foreground": "#FFFFFF", "--ring": "#FFFFFF",
  }));
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await openAdvanced(dialog);
  await button(dialog, "Cinza").click();
  await button(dialog, "Claro").click();
  for (const [label, name] of [["Salvar", "Botão principal"], ["Voltar", "Botão secundário"]]) {
    const buttonSample = dialog.getByRole("group", { name: "Amostra do Canvas" }).getByText(label);
    await expect(buttonSample).toHaveCSS("color", "rgb(255, 255, 255)");
    expect(await readPixels(page, (await buttonSample.screenshot()).toString("base64"), [[.1, .5]])).toEqual(["0,0,0"]);
    const cell = dialog.getByRole("row").filter({ hasText: name }).getByRole("cell").first();
    await expect(cell).toHaveText("21,00∶1 AAA");
    await expect(cell.getByRole("button")).toHaveCount(0);
  }
});

test("offline Create presets distinguish the package default and review partial imports", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await page.context().setOffline(true);
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  const verified = button(dialog, "Padrão do shadcn");
  await expect(verified).toContainText("shadcn@4.24.1");
  await expect(verified).toContainText("gráficos");
  await verified.click();
  await expect(verified).toHaveAttribute("aria-pressed", "true");
  await expect(button(dialog, "Nova")).toHaveAttribute("aria-pressed", "false");
  await expect.poll(() => page.evaluate(() => window.previewShadcnThemeRequests?.at(-1))).toMatchObject({
    style: "nova", font: "Inter", baseColor: "neutral", accentTheme: "default", radiusSource: "style",
  });
  await openAdvanced(dialog);
  const input = dialog.getByLabel(/Código, URL ou flags/);
  await input.fill("c0");
  await button(dialog, "Ler preset").click();
  await expect(dialog.getByRole("alert")).toContainText("CSS ou parâmetros");
  await expect(button(dialog, "Incorporar")).toHaveCount(0);
  await input.fill("--preset buHOyOm --base base");
  await button(dialog, "Ler preset").click();
  const review = dialog.getByRole("region", { name: "Importar tema" });
  await expect(review).toContainText("Configuração personalizada");
  await expect(review).toContainText("Fonte · JetBrains Mono");
  await expect(review).toContainText("chartColor");
  await expect(review).toContainText("A base local radix será mantida");
  await expect(dialog.getByRole("button", { name: /Lyra/ })).toHaveAttribute("aria-pressed", "false");
  await button(dialog, "Incorporar").click();
  await expect(dialog.getByRole("button", { name: /Lyra/ })).toHaveAttribute("aria-pressed", "true");
  await button(dialog, "Revisar alterações").click();
  await button(dialog, "Aplicar tema").click();
  const [applied] = await page.evaluate(() => window.applyShadcnThemeRequests);
  expect(applied).toMatchObject({ style: "lyra", font: "JetBrains Mono", base: "radix", accentTheme: "blue" });
  expect(applied.presetText).toBeUndefined();
});

test("saved themes reopen independently of the official gallery and never apply on save", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  const open = button(page, "Tema shadcn").first();
  await open.click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await button(dialog, "Padrão do shadcn").click();
  const saved = dialog.getByRole("tab", { name: "Meus temas" });
  await expect(saved).toBeVisible({ timeout: 2000 });
  await saved.click();
  await expect(dialog).toContainText(".figmify/shadcn-themes.json");
  await button(dialog, "Favoritar Padrão do shadcn").click();
  await button(dialog, "Favoritos").click();
  await expect(button(dialog, "Vega")).toHaveCount(0);
  await expect(button(dialog, "Padrão do shadcn")).toBeVisible();
  await button(dialog, "Todos").click();
  const name = dialog.getByRole("textbox", { name: "Nome da cópia" });
  await name.fill("   ");
  await expect(button(dialog, "Salvar cópia")).toBeDisabled();
  await name.fill("Oceano");
  const wait = await holdAnswer(page, "update_saved_shadcn_themes");
  await button(dialog, "Salvar cópia").click();
  await wait.held();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeVisible();
  await wait.release();
  await button(dialog, "Renomear Oceano").click();
  await dialog.getByLabel("Novo nome").fill("Mar");
  await button(dialog, "Confirmar nome").click();
  await button(dialog, "Favoritar Mar").click();
  await expect(button(dialog, "Remover Mar dos favoritos")).toBeVisible();
  await button(dialog, "Cancelar").click();
  await button(dialog, "Descartar ajustes").click();
  await page.evaluate(() => { window.hideOfficialThemes = true; });
  await open.click();
  await saved.click();
  await button(dialog, "Favoritos").click();
  await expect(button(dialog, "Padrão do shadcn")).toHaveCount(0);
  await button(dialog, "Mar").click();
  await button(dialog, "Claro").click();
  const primary = dialog.getByText("Salvar", { exact: true });
  await expect(primary).toHaveCSS("height", "32px");
  await expect(primary).toHaveCSS("background-color", "rgb(23, 23, 23)");
  await expect.poll(() => page.evaluate(() => window.previewShadcnThemeRequests.at(-1))).toMatchObject({
    style: "nova", base: "radix", font: "Inter", shadow: 0, syncToCode: false,
  });
  await button(dialog, "Excluir Mar").click();
  await button(dialog, "Manter tema").click();
  await expect(button(dialog, "Mar")).toBeVisible();
  await button(dialog, "Excluir Mar").click();
  await button(dialog, "Confirmar exclusão").click();
  await expect(button(dialog, "Mar")).toHaveCount(0);
  await expect(primary).toHaveCSS("height", "32px");
  expect(await page.evaluate(() => window.applyShadcnThemeRequests ?? [])).toEqual([]);
});

test("theme preview never starts Vite before consent and ignores a late project reply", async ({ page }) => {
  await page.evaluate(() => {
    window.projectDocuments.componentCatalog = { localComponents: [{
      id: "repo-button", name: "Button", filePath: "src/components/ui/button.tsx",
      importPath: "@/components/ui/button", exportType: "named", props: [], sourcePreview: "",
    }] };
    window.workbenchPreviewPlan = {
      repoPath: "/projects/Loja", projectRootRelative: "", frameworkLabel: "Vite", entryHtmlFile: "index.html",
      displayCommand: "node + Vite", dependenciesInstalled: true, revision: "vite1", trusted: false,
      approvalLasts: true, warnings: [],
    };
  });
  await button(page, "Abrir projeto").click();
  const open = button(page, "Tema shadcn").first();
  await open.click();
  const modal = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  const canvas = modal.getByRole("group", { name: "Amostra do Canvas" });
  await expect(canvas).toBeVisible();
  const react = button(modal, "React do projeto");
  await react.click({ timeout: 2500 });
  const start = button(modal, "Iniciar prévia real");
  await start.click();
  const trust = page.getByRole("dialog", { name: /Iniciar prévia real/ });
  await expect(trust).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(trust).toBeHidden();
  await expect(start).toBeFocused();
  await expect(canvas).toBeVisible();
  expect(await page.evaluate(() => window.workbenchPreviewRequests)).toEqual([]);
  await expect(modal.locator("iframe")).toHaveCount(0);
  await button(modal, "Canvas").click();
  const gate = await holdAnswer(page, "workbench_preview_state");
  await react.click();
  await gate.held();
  await page.evaluate(() => window.emitWorkspaceUpdate({ targetRepoPath: "/projects/Outro" }));
  await gate.release();
  await expect(modal).toHaveCount(0);
  await expect(page.locator("iframe")).toHaveCount(0);
  expect(await page.evaluate(() => window.workbenchPreviewRequests)).toEqual([]);
});
