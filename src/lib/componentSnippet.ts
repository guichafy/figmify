// Keep the code copied from Code Connect and Storybook consistent with their controls.
export function componentJsx(
  name: string,
  props: Record<string, string>,
  definitions: { name: string; propType: string }[]
) {
  const attrs: string[] = [];
  for (const [key, value] of Object.entries(props)) {
    if (key === "children" || value === "") continue;
    const type = definitions.find((prop) => prop.name === key)?.propType;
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

export function withImport(
  { name, exportType, importPath }: { name: string; exportType: string; importPath: string },
  snippet: string
) {
  if (!importPath.trim()) return snippet;
  const identifier = exportType === "default" ? name : `{ ${name} }`;
  return `import ${identifier} from ${JSON.stringify(importPath)};\n\n${snippet}`;
}

// Follow the same override precedence as resolve_code_connect_entry in the IR.
export function mappedProps(
  mappings: { figmaProp: string; codeProp: string; fixedValue: string | null; defaultValue: string | null }[],
  overrides: Record<string, unknown>,
  defaults: { name: string; defaultValue: string | null }[]
) {
  const props: Record<string, string> = {};
  for (const prop of defaults) {
    if (prop.defaultValue != null) props[prop.name] = prop.defaultValue;
  }
  const entries = Object.entries(overrides);
  const mapped = new Set<string>();
  for (const mapping of mappings) {
    if (!mapping.codeProp.trim()) continue;
    const name = mapping.figmaProp.toLowerCase();
    mapped.add(name);
    const value = overrides[mapping.figmaProp] ?? entries.find(([key]) => key.toLowerCase() === name)?.[1];
    const resolved = mapping.fixedValue ?? value ?? mapping.defaultValue;
    if (resolved != null) props[mapping.codeProp] = String(resolved);
  }
  for (const [key, value] of entries) {
    if (typeof value === "string" && !mapped.has(key.toLowerCase()) &&
        !mappings.some((mapping) => mapping.codeProp === key)) props[key] = value;
  }
  return props;
}
