import test from "node:test";
import assert from "node:assert/strict";
import {
  groupLibraryComponentSets,
  collectSwappableIcons,
  hasLibraryDocument,
} from "../src/lib/shadcnAssets.ts";

const sampleSets = [
  {
    setId: "100:1",
    setName: "Button",
    docId: "doc-lib",
    properties: { variant: ["default", "outline"], size: ["sm", "default"] },
    propDefs: [],
    variants: [
      { symbolId: "100:2", name: "variant=default, size=default", componentKey: "shadcn:button/default/default", properties: { variant: "default", size: "default" } },
      { symbolId: "100:3", name: "variant=outline, size=sm", componentKey: "shadcn:button/outline/sm", properties: { variant: "outline", size: "sm" } },
    ],
  },
  {
    setId: "100:10",
    setName: "Input",
    docId: "doc-lib",
    properties: { state: ["default", "error"] },
    propDefs: [],
    variants: [
      { symbolId: "100:11", name: "state=default", componentKey: "shadcn:input/default", properties: { state: "default" } },
    ],
  },
  {
    setId: "100:20",
    setName: "Card",
    docId: "doc-lib",
    properties: { variant: ["default"] },
    propDefs: [],
    variants: [
      { symbolId: "100:21", name: "variant=default", componentKey: "shadcn:card/default", properties: { variant: "default" } },
    ],
  },
  {
    setId: "100:30",
    setName: "Alert",
    docId: "doc-lib",
    properties: { variant: ["default", "destructive"] },
    propDefs: [],
    variants: [
      { symbolId: "100:31", name: "variant=default", componentKey: "shadcn:alert/default", properties: { variant: "default" } },
    ],
  },
  {
    setId: "100:40",
    setName: "WidgetCustom",
    docId: "doc-lib",
    properties: {},
    propDefs: [],
    variants: [
      { symbolId: "100:41", name: "default", componentKey: "custom:widget", properties: {} },
    ],
  },
];

test("groupLibraryComponentSets groups sets into pt-BR categories and filters by query", () => {
  const groups = groupLibraryComponentSets(sampleSets, "");
  assert.deepEqual(
    groups.map((g) => g.label),
    ["Ações", "Formulários", "Estrutura", "Feedback", "Outros"]
  );
  assert.equal(groups[0].items[0].setName, "Button");
  assert.equal(groups[0].items[0].variantCount, 2);
  assert.equal(groups[1].items[0].setName, "Input");
  assert.equal(groups[2].items[0].setName, "Card");
  assert.equal(groups[3].items[0].setName, "Alert");
  assert.equal(groups[4].items[0].setName, "WidgetCustom");

  const filtered = groupLibraryComponentSets(sampleSets, "inpu");
  assert.equal(filtered.length, 1);
  assert.equal(filtered[0].label, "Formulários");
  assert.equal(filtered[0].items.length, 1);
  assert.equal(filtered[0].items[0].setName, "Input");
});

test("sets of the same name say where they come from, and the used ones come first", () => {
  const set = (docId, setId, setName, page) => ({
    docId, setId, setName, ...(page && { page }), properties: {}, propDefs: [],
    variants: [{ symbolId: `${setId}/a`, name: "a", componentKey: null, properties: {} }, { symbolId: `${setId}/b`, name: "b", componentKey: null, properties: {} }],
  });
  const sets = [
    set("app", "1", "Button"), set("app", "2", "Button", "• Buttons"), set("app", "3", "Button", "• Buttons"),
    set("app", "4", "Button", "Components"), set("app", "5", "Avatar", "• Avatars"),
  ];
  const instance = (symbolId, extra = {}) => ({ nodeType: "INSTANCE", instanceRef: { symbolId, sourceDocId: null, ...extra }, children: [] });
  const frame = (children, extra = {}) => ({ nodeType: "FRAME", children, ...extra });
  const documents = [{ id: "app", name: "Template.fig", pages: [frame([
    frame([instance("4/b"), instance("4/a"), instance("3/a")]),
    // A component that uses another one is not a screen.
    frame([instance("2/a"), instance("2/a"), instance("2/a")], { isComponentSet: true }),
  ])] }];
  const buttons = (query, docs = documents) => groupLibraryComponentSets(sets, query, docs)
    .flatMap((group) => group.items).map((item) => [item.setId, item.origin, item.uses]);
  assert.deepEqual(buttons("button"), [
    ["4", "Components", 2], ["3", "• Buttons · 2 de 2", 1], ["1", "Biblioteca do arquivo", 0], ["2", "• Buttons · 1 de 2", 0],
  ]);
  assert.deepEqual(buttons("avatar"), [["5", null, 0]]);
  assert.deepEqual(buttons("button components").map(([id]) => id), ["4"]);
  assert.deepEqual(buttons("biblioteca").map(([id]) => id), ["1"]);

  const both = [set("app", "4", "Button", "Components"), set("kit", "4", "Button", "Components")];
  assert.deepEqual(groupLibraryComponentSets(both, "", [...documents, { id: "kit", name: "Kit.fig", pages: [] }])[0].items.map((item) => item.origin),
    ["Template.fig · Components", "Kit.fig · Components"]);
});

test("collectSwappableIcons finds vector SYMBOL icons and respects preferredKeys order", () => {
  const docs = [
    {
      id: "doc-lib",
      name: "Biblioteca.ds.fig",
      filePath: null,
      role: "design_system",
      figmaVersion: 101,
      magic: "fig-kiwi",
      nodeCount: 3,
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
          children: [
            {
              id: "20:1",
              docId: "doc-lib",
              name: "search",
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
              componentKey: "shadcn:icon/search",
              isComponentSet: false,
              instanceRef: null,
              boundVariables: {},
              vectorPaths: [{ data: "M2 2 L10 10", windingRule: "NONZERO" }],
              children: [],
            },
            {
              id: "20:2",
              docId: "doc-lib",
              name: "plus",
              nodeType: "SYMBOL",
              visible: true,
              opacity: 1,
              x: 32,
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
              componentKey: "shadcn:icon/plus",
              isComponentSet: false,
              instanceRef: null,
              boundVariables: {},
              vectorPaths: [{ data: "M8 2 V14 M2 8 H14", windingRule: "NONZERO" }],
              children: [],
            },
          ],
        },
      ],
      components: [],
      variables: [],
      images: {},
      thumbnailDataUri: null,
    },
  ];

  const all = collectSwappableIcons(docs);
  assert.equal(all.length, 2);
  assert.equal(all[0].value, "shadcn:icon/plus");
  assert.equal(all[1].value, "shadcn:icon/search");
  assert.equal(all[0].vectorPaths.length, 1);

  const preferred = collectSwappableIcons(docs, ["shadcn:icon/search"]);
  assert.equal(preferred.length, 1);
  assert.equal(preferred[0].name, "search");
  assert.equal(hasLibraryDocument(docs), true);
  assert.equal(hasLibraryDocument([{ ...docs[0], role: "screen" }]), false);
});
