import type { DesignSystemProfile, FigNode, WorkspaceSnapshot } from "../types";

export const screenSizes = {
  desktop: { label: "Desktop", width: 1440, height: 900 },
  tablet: { label: "Tablet", width: 768, height: 1024 },
  mobile: { label: "Celular", width: 390, height: 844 },
};

type IncludedTemplate = "login" | "dashboard" | "checkout" | "example";
export type ProjectTemplate = IncludedTemplate | { custom: string };

export type TemplateInput = { origin: "agent"; prompt: string } | { origin: "figma"; path: string };
export interface PersonalTemplate {
  id: string;
  name: string;
  origin: TemplateInput["origin"];
  profileId: string;
  profileName: string;
  brandColor: string;
}
export interface TemplatePreview {
  frame: FigNode;
  images: Record<string, string>;
  pageCount: number;
}
export interface TemplateDraft {
  id: string;
  preview: TemplatePreview;
}
export type ProfileOption = Pick<DesignSystemProfile, "id" | "name" | "brandColor"> & { templateId?: string };

export function templateProfiles(configured: ProfileOption[], saved: PersonalTemplate[]) {
  const profiles = new Map(configured.map(p => [p.id, p]));
  for (const { id: templateId, profileId: id, profileName: name, brandColor } of saved) {
    if (!profiles.has(id)) profiles.set(id, { id, name, brandColor, templateId });
  }
  return [...profiles.values()];
}

export function templateOptions(profileId: string, configured: ProfileOption[], saved: PersonalTemplate[]) {
  const personal = saved.filter(t => t.profileId === profileId);
  const included = configured.some(p => p.id === profileId) ? projectTemplates(profileId) : [];
  return [
    ...personal.map(t => ({ id: t.id, label: t.name, value: { custom: t.id }, personal: t })),
    ...included.map(t => ({ ...t, value: t.id, personal: null })),
  ];
}

export type ProjectSource =
  | { mode: "blank"; preset: keyof typeof screenSizes }
  | { mode: "template"; template: ProjectTemplate }
  | { mode: "figma"; path: string };

export type ProjectRequest =
  | { kind: "open"; path: string }
  | { kind: "create"; parent: string; name: string; profileId: string; source: ProjectSource };

export function projectTemplates(profileId: string) {
  const choices: { id: IncludedTemplate; label: string }[] = [
    { id: "login", label: "Login" },
    { id: "dashboard", label: "Painel" },
    { id: "checkout", label: "Checkout" },
  ];
  if (profileId === "acme-ds") choices.push({ id: "example", label: "Acme Checkout" });
  return choices;
}

// Mirrors `stack_for` in src-tauri/src/workspace/web_app/mod.rs, only to say what is coming.
function stackTools({ id, spec, styling }: Pick<DesignSystemProfile, "id" | "spec" | "styling">): string[] {
  if (id === "shadcn-ui") return ["Tailwind CSS", "Radix UI"];
  if (id === "cupertino-ui") return ["Tailwind CSS", "Base UI"];
  return spec === "material-design" || styling === "mui_sx" ? ["Material UI"] : ["Tailwind CSS"];
}

// Without a profile, only what every app has.
export function appDetails(profile: Pick<DesignSystemProfile, "id" | "spec" | "styling"> | null) {
  return {
    tools: ["React", "Vite", "TypeScript", ...(profile ? stackTools(profile) : []), "npm"],
    folders: [
      { path: "src/components", use: "componentes" },
      { path: "src/styles", use: "cores e medidas" },
      { path: "src/mocks", use: "respostas de exemplo" },
      { path: "api", use: "contrato da API" },
    ],
  };
}

// `missing` are imports. One of them, such as a package, may serve many components, and the same
// component may be in the catalog and in Code Connect.
export function switchWarning(
  { name, catalogComponents, codeConnect }: Pick<DesignSystemProfile, "name" | "catalogComponents" | "codeConnect">,
  missing: string[],
): string {
  const used = [
    ...catalogComponents.map(c => [c.name, c.importPath]),
    ...codeConnect.entries.map(e => [e.componentName, e.importPath]),
  ].filter(([, path]) => missing.includes(path));
  // None is known when the profile changed after it was read here.
  const count = new Set(used.map(pair => JSON.stringify(pair))).size || missing.length;
  const absent = count === 1 ? `1 componente de ${name} não existe` : `${count} componentes de ${name} não existem`;
  return `O app foi criado com outra base. ${absent} neste projeto, e nada será convertido.`;
}

export function pathName(path: string) {
  return path.split(/[/\\]/).filter(Boolean).at(-1) || path;
}

export function unsavedDocuments(workspace: Pick<WorkspaceSnapshot, "history" | "documents">) {
  return workspace.documents.filter(doc => !doc.filePath || workspace.history?.[doc.id]?.dirty);
}

const recentsKey = "figmify.recent-projects";

export function recentProjects(): string[] {
  try {
    const paths: unknown = JSON.parse(localStorage.getItem(recentsKey) ?? "[]");
    return Array.isArray(paths) ? paths.filter(p => typeof p === "string" && p.length > 0).slice(0, 6) : [];
  } catch {
    return [];
  }
}

export function saveRecents(paths: string[]) {
  try {
    localStorage.setItem(recentsKey, JSON.stringify([...new Set(paths)].slice(0, 6)));
  } catch {
    // Opening a project still works if local storage is unavailable.
  }
}
