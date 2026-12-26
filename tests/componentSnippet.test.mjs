import assert from "node:assert/strict";
import test from "node:test";
import { componentJsx, mappedProps, withImport } from "../src/lib/componentSnippet.ts";
import { findCodeConnectEntry } from "../src/lib/figmaGeometry.ts";

test("JSX keeps disabled booleans and numbers distinct from string props", () => {
  const definitions = [
    { name: "enabled", propType: "boolean" },
    { name: "count", propType: "number" },
    { name: "label", propType: "string" },
  ];
  const props = { enabled: "false", count: "0", label: "true" };
  assert.equal(componentJsx("Button", props, definitions),
    '<Button enabled={false} count={0} label="true" />');
  assert.equal(componentJsx("Button", { enabled: "true", children: "Salvar" }, definitions),
    "<Button enabled>Salvar</Button>");
});

test("JSX preserves literal quotes, line breaks and angle brackets in user text", () => {
  const title = 'Seleção "A" & B\nDetalhes';
  const children = 'Preço < R$ 10 {hoje}';
  assert.equal(componentJsx("Card", { title, children }, []),
    `<Card title={${JSON.stringify(title)}}>{${JSON.stringify(children)}}</Card>`);
});

test("copying a component includes only a valid configured import", () => {
  const named = { name: "Card", exportType: "named", importPath: "@app/ui" };
  assert.equal(withImport(named, "<Card />"), 'import { Card } from "@app/ui";\n\n<Card />');
  assert.equal(withImport({ ...named, exportType: "default" }, "<Card />"),
    'import Card from "@app/ui";\n\n<Card />');
  assert.equal(withImport({ ...named, importPath: "" }, "<Card />"), "<Card />");
});

test("only mapped overrides are emitted, with fixed values ahead of overrides, componentProps and variants", () => {
  const props = mappedProps([
    { figmaProp: "label", codeProp: "children", fixedValue: null, defaultValue: "Salvar" },
    { figmaProp: "active", codeProp: "checked", fixedValue: null, defaultValue: "true" },
    { figmaProp: "disabled", codeProp: "disabled", fixedValue: null, defaultValue: "false" },
    { figmaProp: "size", codeProp: "size", fixedValue: "md", defaultValue: "sm" },
    { figmaProp: "tone", codeProp: "color", fixedValue: null, defaultValue: "success" },
  ],
  { Label: "Continuar", Active: false, size: "lg", title: "Pedido" },
  { Tone: "warning", active: "true", disabled: "false" },
  { label: "PropLabel", disabled: true });
  assert.deepEqual(props, { children: "Continuar", checked: "false", disabled: "true", size: "md", color: "warning" });
});

test("a linked layer follows Code Connect key, exact name and wildcard priorities", () => {
  const wildcard = { figmaNamePattern: "Button/*" };
  const exact = { figmaNamePattern: "Button/Primary" };
  const keyed = {
    figmaComponentKey: "ds:primary", figmaNamePattern: "Button/Main",
    componentName: "Button", exportType: "default", importPath: "@app/ui/button",
    propMappings: [
      { figmaProp: "title", codeProp: "label", propType: "string" },
      { figmaProp: "disabled", codeProp: "disabled", propType: "boolean" },
      { figmaProp: "tone", codeProp: "kind", propType: "enum" },
    ],
  };
  const registry = { entries: [wildcard, exact, keyed] };
  const node = {
    name: "Button/Primary", nodeType: "INSTANCE", variantProperties: { tone: "brand" },
    instanceRef: {
      componentKey: "ds:primary",
      overrides: { Title: "A & B", disabled: false, children: "unsupported" },
    },
  };
  assert.equal(findCodeConnectEntry(node, registry), keyed);
  const props = mappedProps(keyed.propMappings, node.instanceRef.overrides, node.variantProperties);
  const jsx = componentJsx(keyed.componentName, props, keyed.propMappings);
  assert.equal(withImport({ ...keyed, name: keyed.componentName }, jsx),
    'import Button from "@app/ui/button";\n\n<Button label={"A & B"} disabled={false} kind="brand" />');
  const symbol = { nodeType: "SYMBOL", name: "Button/Primary" };
  assert.equal(findCodeConnectEntry(symbol, registry), exact);
  assert.equal(findCodeConnectEntry({ ...symbol, name: "Button/Danger" }, registry), wildcard);
  assert.equal(findCodeConnectEntry({ ...symbol, nodeType: "FRAME" }, registry), null);
  assert.equal(findCodeConnectEntry({ ...symbol, nodeType: "FRAME", isComponentSet: true }, registry), exact);
});

test("a Figma state axis turns on the boolean prop with the same name", () => {
  const mappings = [{ figmaProp: "disabled", codeProp: "disabled", propType: "boolean", defaultValue: "false" }];
  assert.deepEqual(mappedProps(mappings, {}, { state: "Disabled" }), { disabled: "true" });
  assert.deepEqual(mappedProps(mappings, {}, { State: "disabled" }), { disabled: "true" });
  assert.deepEqual(mappedProps(mappings, {}, { state: "default" }), { disabled: "false" });
  // An explicit value still wins over the state axis.
  assert.deepEqual(mappedProps(mappings, { disabled: false }, { state: "disabled" }), { disabled: "false" });
  assert.deepEqual(mappedProps(mappings, {}, { disabled: "false", state: "disabled" }), { disabled: "false" });
  // Only booleans read the state axis.
  const text = [{ figmaProp: "error", codeProp: "message", propType: "string", defaultValue: null }];
  assert.deepEqual(mappedProps(text, {}, { state: "error" }), {});
});

test("lets the chosen variant win over the defaults of the component set", () => {
  const mappings = [
    { codeProp: "disabled", figmaProp: "disabled", propType: "boolean", defaultValue: "false" },
    { codeProp: "children", figmaProp: "label", propType: "string", defaultValue: "Continuar" },
  ];
  assert.deepEqual(
    mappedProps(mappings, {}, { state: "disabled" }, {}, { disabled: false, label: "Salvar" }),
    { disabled: "true", children: "Salvar" },
  );
});

test("a variant uses the link of its set, unless the variant has its own", () => {
  const link = (id, figmaNamePattern) => ({ id, figmaComponentKey: "", figmaNamePattern });
  const variant = { nodeType: "INSTANCE", name: "Salvar", instanceRef: { componentName: "Style=Text, Icon=On", setName: "Button" } };
  const registry = { entries: [link("whole", "button")] };
  assert.equal(findCodeConnectEntry(variant, registry).id, "whole");
  registry.entries.push(link("pinned", "Style=Text, Icon=On"));
  assert.equal(findCodeConnectEntry(variant, registry).id, "pinned");
});
