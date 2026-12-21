import assert from "node:assert/strict";
import test from "node:test";
import { componentJsx, mappedProps, withImport } from "../src/lib/componentSnippet.ts";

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

test("mapping an override renames the source prop without duplicating it", () => {
  const props = mappedProps([
    { figmaProp: "label", codeProp: "children", fixedValue: null, defaultValue: "Salvar" },
    { figmaProp: "active", codeProp: "checked", fixedValue: null, defaultValue: "true" },
    { figmaProp: "size", codeProp: "size", fixedValue: "md", defaultValue: "sm" },
  ], { Label: "Continuar", Active: false, size: "lg", title: "Pedido" }, []);
  assert.deepEqual(props, { children: "Continuar", checked: "false", size: "md", title: "Pedido" });
});
