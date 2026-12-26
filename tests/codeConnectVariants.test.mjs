import assert from "node:assert/strict";
import test from "node:test";
import { componentDefaults, figmaVariants, unmappedVariantValues } from "../src/lib/codeConnectVariants.ts";
import { findFigmaNodeForPreview } from "../src/lib/figmaGeometry.ts";

const symbol = (id, variantProperties) => ({ id, name: id, nodeType: "SYMBOL", variantProperties, children: [] });

test("lists each variant of a component set with its Figma axes", () => {
  const set = { isComponentSet: true, children: [symbol("a", { variant: "default", size: "sm" }),
    { id: "note", nodeType: "TEXT", variantProperties: {} }, symbol("b", { variant: "outline", size: "sm" })] };
  assert.deepEqual(figmaVariants(set).map(({ id, label }) => [id, label]),
    [["a", "variant: default · size: sm"], ["b", "variant: outline · size: sm"]]);
  assert.deepEqual(figmaVariants({ isComponentSet: false, children: [symbol("a", {})] }), []);
  assert.deepEqual(figmaVariants(null), []);
});

test("reads the text and boolean defaults the Figma component draws with", () => {
  assert.deepEqual(componentDefaults({ componentPropDefs: [
    { name: "label", propType: "TEXT", defaultValue: "Continuar" },
    { name: "disabled", propType: "BOOLEAN", defaultValue: false },
    { name: "icon", propType: "INSTANCE_SWAP", defaultValue: "shadcn:icon/plus" },
  ] }), { label: "Continuar", disabled: false });
  assert.deepEqual(componentDefaults(null), {});
});

test("reports the variant values that have no React prop", () => {
  const disabled = [{ figmaProp: "disabled", codeProp: "disabled", propType: "boolean" }];
  assert.deepEqual(unmappedVariantValues(disabled, [], { state: "disabled" }), []);
  assert.deepEqual(unmappedVariantValues(disabled, [], { state: "default" }), []);
  assert.deepEqual(unmappedVariantValues(disabled, [], { state: "focus" }), ["state=focus"]);
  assert.deepEqual(unmappedVariantValues([], [], { size: "lg" }), ["size=lg"]);
  const variant = [{ figmaProp: "Variant", codeProp: "variant", propType: "enum" }];
  const specs = [{ name: "variant", options: ["default", "outline"] }];
  assert.deepEqual(unmappedVariantValues(variant, specs, { variant: "outline" }), []);
  assert.deepEqual(unmappedVariantValues(variant, specs, { variant: "metric" }), ["variant=metric"]);
});

test("prefers the component that carries the key over an icon that only matches the name pattern", () => {
  const icon = { id: "icon", name: "alert-circle", nodeType: "SYMBOL", children: [] };
  const alert = { id: "alert", name: "Alert", componentKey: "shadcn:alert", isComponentSet: true, children: [] };
  const library = {
    id: "ds", name: "Biblioteca", role: "design_system",
    pages: [{ id: "icons", name: "Ícones", children: [icon] }, { id: "page", name: "Componentes", children: [alert] }],
  };

  assert.equal(findFigmaNodeForPreview([library], "shadcn:alert", "Alert*")?.node.id, "alert");
  assert.equal(findFigmaNodeForPreview([library], null, "Alert*")?.node.id, "alert");
  assert.equal(findFigmaNodeForPreview([library], null, "alert-*")?.node.id, "icon");
});

test("opens a component set on its default variant", () => {
  const set = { isComponentSet: true, children: [
    symbol("small", { size: "sm", variant: "default" }),
    symbol("base", { size: "default", variant: "default" }),
  ] };
  assert.deepEqual(figmaVariants(set).map((item) => item.node.id), ["base", "small"]);
});
