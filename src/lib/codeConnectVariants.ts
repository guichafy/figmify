import type { FigNode, PropMapping, ScannedComponent } from "../types/index.ts";

export interface FigmaVariant {
  id: string;
  label: string;
  node: FigNode;
}

export function figmaVariants(set: FigNode | null | undefined): FigmaVariant[] {
  if (!set?.isComponentSet) return [];
  // The default look comes first, whatever order the file lists the variants in.
  const usual = (node: FigNode) => Object.values(node.variantProperties ?? {}).every((value) => value === "default");
  return set.children.filter((child) => child.nodeType === "SYMBOL")
    .sort((a, b) => Number(usual(b)) - Number(usual(a)))
    .map((node) => ({
      id: node.id,
      label: Object.entries(node.variantProperties ?? {}).map(([name, value]) => `${name}: ${value}`).join(" · ")
        || node.name,
      node,
    }));
}

// A variant of a set draws with the property defaults of the set, not with an instance's values.
export function componentDefaults(set: FigNode | null | undefined): Record<string, unknown> {
  return Object.fromEntries((set?.componentPropDefs ?? [])
    .filter((def) => def.propType === "TEXT" || def.propType === "BOOLEAN")
    .map((def) => [def.name, def.defaultValue]));
}

export function unmappedVariantValues(
  mappings: PropMapping[],
  specs: ScannedComponent["props"],
  variant: Record<string, string> = {},
) {
  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
  return Object.entries(variant).filter(([axis, value]) => {
    if (same(value, "default")) return false;
    const mapping = mappings.find((item) => same(item.figmaProp, axis));
    if (mapping) {
      const options = specs.find((spec) => spec.name === mapping.codeProp)?.options;
      return !!options?.length && !options.includes(value);
    }
    return !(same(axis, "state") && mappings.some((item) => item.propType === "boolean" && same(item.figmaProp, value)));
  }).map(([axis, value]) => `${axis}=${value}`);
}
