import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (scope, name) => scope.getByRole("button", { name, exact: true });

function seedShadcnWorkspace() {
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
            activeModeId: "10:11",
            activeModes: { "10:1": "10:11", "10:2": "10:21" },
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
      defaultModeId: "10:11",
      modes: [
        { modeId: "10:10", name: "Light" },
        { modeId: "10:11", name: "Dark" },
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
      { modeId: "10:10", name: "Light" },
      { modeId: "10:11", name: "Dark" },
    ],
  };
}

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.addInitScript(seedShadcnWorkspace);
  await page.goto(origin);
});

test.afterEach(async ({ page }) => {
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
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

  // 3. Switch simultaneous multi-collection modes Theme (Light) and Style (Lyra) from frame toolbar
  await page.getByRole("button", { name: "Modos de 2 coleções" }).click();
  await page.getByLabel("Modo da coleção Theme").selectOption("10:10");
  await page.getByLabel("Modo da coleção Style").selectOption("10:24");
  const modeCalls = await page.evaluate(() => window.collectionModeRequests);
  expect(modeCalls).toEqual([
    { docId: "doc-screen", nodeId: "1:1", collectionId: "10:1", modeId: "10:10" },
    { docId: "doc-screen", nodeId: "1:1", collectionId: "10:2", modeId: "10:24" },
  ]);

  // 4. Open Tema shadcn dialog, paste tweakcn CSS with WCAG warning, test Cancel (no mutation), then Apply
  await page.getByRole("button", { name: "Tema shadcn", exact: true }).first().click();
  const themeDialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await expect(themeDialog).toBeVisible();

  await themeDialog.getByRole("tab", { name: "Importar tweakcn CSS" }).click();
  await themeDialog
    .getByLabel("CSS do tema tweakcn ou shadcn")
    .fill(":root { --background: #FFFFFF; --foreground: #777777; }");
  await expect(themeDialog.getByRole("alert")).toContainText("Avisos de contraste WCAG");

  // Cancel must NOT apply any mutation
  await button(themeDialog, "Cancelar").click();
  await expect(themeDialog).toBeHidden();
  expect(await page.evaluate(() => window.applyShadcnThemeRequests ?? [])).toEqual([]);

  // Reopen, pick Lyra (verify locked radius) and apply theme
  await page.getByRole("button", { name: "Tema shadcn", exact: true }).first().click();
  await expect(themeDialog).toBeVisible();
  await themeDialog.getByRole("button", { name: /Lyra/ }).click();
  await expect(themeDialog.getByLabel("Raio de borda")).toBeDisabled();
  await button(themeDialog, "Aplicar tema").click();
  await expect(themeDialog).toBeHidden();

  const applied = await page.evaluate(() => window.applyShadcnThemeRequests);
  expect(applied).toHaveLength(1);
  expect(applied[0]).toMatchObject({ style: "lyra", radius: "0rem" });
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
  await dialog.getByRole("tab", { name: "Importar tweakcn CSS" }).click();
  const css = ":root { --background: #FFFFFF; --foreground: #777777; }";
  const draft = dialog.getByLabel("CSS do tema tweakcn ou shadcn");
  await draft.fill(css);
  await page.evaluate(() => window.emitCatalogUpdate({
    detectedShadcn: { uiAlias: "@/components/ui", base: "base", registries: [] },
  }));
  await expect(dialog.getByRole("alert")).toContainText("Avisos de contraste WCAG");
  await expect(draft).toHaveValue(css);
  await button(dialog, "Cancelar").click();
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
  await menu.getByLabel("Modo da coleção Semantic Colors").selectOption("10:10");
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

test("theme studio previews edits and waits for explicit disk sync", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await page.getByRole("tab", { name: "Assets" }).click();
  await button(page, "Tema shadcn").first().click();
  const dialog = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await expect(dialog.getByText("Contraste WCAG · texto normal")).toBeVisible();
  await expect(dialog.getByLabel("Sincronizar com o código do projeto")).not.toBeChecked();
  await dialog.getByLabel("Inverter luminosidade", { exact: false }).check();
  await dialog.getByLabel("Croma", { exact: true }).press("ArrowRight");
  await dialog.getByLabel("Fonte", { exact: true }).selectOption("Georgia");
  await dialog.getByLabel("Sombras", { exact: true }).selectOption("3");
  await button(dialog, "Aplicar tema").click();
  const [input] = await page.evaluate(() => window.applyShadcnThemeRequests);
  expect(input).toMatchObject({ syncToCode: false, font: "Georgia", shadow: 3 });
  expect(input.css).toMatch(/:root .*oklch.*\n\.dark .*oklch/);
});
