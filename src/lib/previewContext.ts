import type { ScannedComponent } from "../types/index.ts";

export interface ProviderConfig {
  key: string;
  props: string;
}

export interface PreviewContext {
  isolated: boolean;
  providers: ProviderConfig[];
}

export const emptyContext: PreviewContext = { isolated: false, providers: [] };

// Scan IDs can change when another export is added. Persist the exact export identity.
export function providerKey(component: ScannedComponent) {
  return JSON.stringify([component.filePath, component.name, component.exportType]);
}

export function providerOptions(catalog: ScannedComponent[]) {
  return catalog.filter((item) => item.id.startsWith("repo-") && item.filePath.endsWith(".tsx"))
    .sort((a, b) => Number(/provider/i.test(b.name)) - Number(/provider/i.test(a.name)) || a.name.localeCompare(b.name));
}

export function readContext(key: string): PreviewContext {
  const raw = localStorage.getItem(key);
  if (raw === null) return emptyContext;
  const config = JSON.parse(raw);
  if (typeof config?.isolated !== "boolean" || !Array.isArray(config.providers) ||
      !config.providers.every((p: ProviderConfig) => typeof p?.key === "string" && typeof p.props === "string")) {
    throw new Error("Configuração inválida");
  }
  return config;
}

function validData(value: unknown, depth = 0): boolean {
  if (depth > 12 || typeof value === "number" && !Number.isFinite(value)) return false;
  if (!value || typeof value !== "object") return true;
  return Object.entries(value).every(([name, child]) =>
    !["__proto__", "prototype", "constructor", "dangerouslySetInnerHTML"].includes(name) &&
    !/^(password|authorization|accessToken|apiKey|secret|privateKey|cookie)$/i.test(name.replace(/[-_]/g, "")) &&
    validData(child, depth + 1));
}

export function resolveContext(config: PreviewContext, catalog: ScannedComponent[], allowMissing = false) {
  const options = providerOptions(catalog);
  return {
    isolated: config.isolated,
    providers: config.providers.map(({ key, props }, index) => {
      const matches = options.filter((item) => providerKey(item) === key);
      if (matches.length !== 1 && !allowMissing) throw new Error(`Escolha o provider ${index + 1} no catálogo atual ou remova-o.`);
      let data;
      try {
        data = JSON.parse(props.trim() || "{}");
      } catch {
        throw new Error(`O JSON do provider ${index + 1} é inválido.`);
      }
      if (!data || typeof data !== "object" || Array.isArray(data) || !validData(data) ||
          Object.keys(data).some((name) => /^(children|ref|key)$|^on[A-Z]/.test(name))) {
        throw new Error(`Use um objeto JSON com dados de exemplo no provider ${index + 1}. Remova campos reservados e credenciais.`);
      }
      // A stale provider must invalidate only isolated measurements, not live page readings.
      return { componentId: matches.length === 1 ? matches[0].id : null, key, props: data as Record<string, unknown> };
    }),
  };
}

export type ResolvedContext = ReturnType<typeof resolveContext>;
