import type { PropMapping } from "../types";

// Keep the code copied from Code Connect and the component catalog consistent with their controls.
export function componentJsx(
  name: string,
  props: Record<string, string>,
  definitions: ({ name: string; propType: string } | PropMapping)[]
) {
  const attrs: string[] = [];
  for (const [key, value] of Object.entries(props)) {
    if (key === "children" || value === "") continue;
    const type = definitions.find((prop) => ("name" in prop ? prop.name : prop.codeProp) === key)?.propType;
    if (type === "boolean" && (value === "true" || value === "false")) {
      attrs.push(value === "true" ? key : `${key}={false}`);
    } else if (type === "number" && value.trim() && Number.isFinite(Number(value))) {
      attrs.push(`${key}={${Number(value)}}`);
    } else {
      const literal = JSON.stringify(value);
      attrs.push(`${key}=${/["&\\\n\r]/.test(value) ? `{${literal}}` : literal}`);
    }
  }
  const tag = [name, ...attrs].join(" ");
  const children = props.children;
  if (!children) return `<${tag} />`;
  const text = /[<>&{}\n\r]/.test(children) ? `{${JSON.stringify(children)}}` : children;
  return `<${tag}>${text}</${name}>`;
}

type ImportTarget = { name: string; exportType: string; importPath: string };

export function componentImport({ name, exportType, importPath }: ImportTarget) {
  if (!importPath.trim()) return "";
  const identifier = exportType === "default" ? name : `{ ${name} }`;
  return `import ${identifier} from ${JSON.stringify(importPath)};`;
}

export function withImport(component: ImportTarget, snippet: string) {
  const statement = componentImport(component);
  return statement ? `${statement}\n\n${snippet}` : snippet;
}

function figmaProperty(source: Record<string, unknown>, name: string) {
  if (Object.hasOwn(source, name)) return source[name];
  const lower = name.toLowerCase();
  return Object.entries(source).find(([key]) => key.toLowerCase() === lower)?.[1];
}

// Figma kits often model a boolean such as `disabled` as one value of a `state` axis.
function stateFlag(variants: Record<string, string>, mapping: PropMapping) {
  if (mapping.propType !== "boolean") return undefined;
  const state = figmaProperty(variants, "state");
  return String(state).toLowerCase() === mapping.figmaProp.toLowerCase() ? "true" : undefined;
}

// Keep the Inspector and Code Connect aligned with CodeConnectEntry::resolve_props.
// Unmapped overrides describe layers, not necessarily props on the React export.
export function mappedProps(
  mappings: PropMapping[],
  overrides: Record<string, unknown> = {},
  variants: Record<string, string> = {},
  componentProps: Record<string, unknown> = {},
  // Defaults declared by a component set describe no layer in particular, so the variant wins over them.
  setDefaults: Record<string, unknown> = {}
) {
  const props: Record<string, string> = {};
  for (const mapping of mappings) {
    if (!mapping.codeProp.trim()) continue;
    const resolved = mapping.fixedValue
      ?? figmaProperty(overrides, mapping.figmaProp)
      ?? figmaProperty(componentProps, mapping.figmaProp)
      ?? figmaProperty(variants, mapping.figmaProp)
      ?? stateFlag(variants, mapping)
      ?? figmaProperty(setDefaults, mapping.figmaProp)
      ?? mapping.defaultValue;
    if (resolved != null) props[mapping.codeProp] = String(resolved);
  }
  return props;
}
