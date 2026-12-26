import type { DesignSystemProfile, FigNode, WorkspaceSnapshot } from "../types";

export const screenSizes = {
  desktop: { label: "Desktop", width: 1440, height: 900 },
  tablet: { label: "Tablet", width: 768, height: 1024 },
  mobile: { label: "Celular", width: 390, height: 844 },
};

type IncludedTemplate = "login" | "dashboard" | "checkout";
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
  const included = configured.some(p => p.id === profileId) ? projectTemplates : [];
  return [
    ...personal.map(t => ({ id: t.id, label: t.name, value: { custom: t.id }, personal: t })),
    ...included.map(t => ({ ...t, value: t.id, personal: null })),
  ];
}

/** What a `.fig` shows about itself without being opened. */
export interface FigPreview {
  bytes: number;
  images: number;
  thumbnail: string | null;
}

/** Files duplicated from the Figma Community carry its name, which nobody wants in the folder and in the app. */
export function suggestedName(path: string): string {
  return pathName(path)
    .replace(/\.fig$/i, "")
    .replace(/(\s*\((community|comunidade|copy|cópia|\d+)\))+\s*$/i, "")
    .replace(/[\s/\\:]+/g, " ")
    .replace(/^[\s.]+|[\s.]+$/g, "");
}

export function fileSize(bytes: number): string {
  const mega = bytes / 1e6;
  const [value, unit] = mega >= 1 ? [mega, "MB"] : [Math.max(bytes / 1e3, 1), "KB"];
  return `${value.toLocaleString("pt-BR", { maximumFractionDigits: value < 10 ? 1 : 0 })} ${unit}`;
}

export type CreationStep = "reading" | "app" | "copying" | "opening";

export function creationStatus(step: CreationStep, mode: ProjectSource["mode"]): string {
  const steps: Record<CreationStep, string> = {
    reading: mode === "figma" ? "Lendo o arquivo do Figma…" : "Preparando a tela…",
    app: "Montando o app React…",
    copying: "Copiando os arquivos para a pasta…",
    opening: "Abrindo as telas…",
  };
  const names = Object.keys(steps);
  return `${steps[step]} Etapa ${names.indexOf(step) + 1} de ${names.length}`;
}

export type ProjectSource =
  | { mode: "blank"; preset: keyof typeof screenSizes }
  | { mode: "template"; template: ProjectTemplate }
  | { mode: "figma"; path: string; origin?: DesignOrigin };

/** As the person wrote it. It becomes the credit in the README of the project. */
export interface DesignOrigin {
  title: string;
  url: string;
  author: string;
  license: string;
}

export type ProjectRequest =
  | { kind: "open"; path: string }
  | { kind: "create"; parent: string; name: string; profileId: string; source: ProjectSource };

export const projectTemplates: { id: IncludedTemplate; label: string }[] = [
  { id: "login", label: "Login" },
  { id: "dashboard", label: "Painel" },
  { id: "checkout", label: "Checkout" },
];

type AppProfile = Pick<DesignSystemProfile, "spec" | "primitives">;

// Mirrors `stack_for` and `primitives` in src-tauri/src/workspace/web_app/mod.rs, only to say what is coming.
function stackTools({ spec, primitives }: AppProfile): string[] {
  if (spec !== "shadcn-registry" || primitives === "react-aria") return ["Tailwind CSS"];
  return ["Tailwind CSS", primitives === "base-ui" ? "Base UI" : "Radix UI"];
}

// Without a profile, only what every app has.
export function appDetails(profile: AppProfile | null) {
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
export function missingComponents(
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
  return `${absent} neste projeto`;
}

export function pathName(path: string) {
  return path.split(/[/\\]/).filter(Boolean).at(-1) || path;
}

export function unsavedDocuments(workspace: Pick<WorkspaceSnapshot, "history" | "documents">) {
  return workspace.documents.filter(doc => !doc.filePath || workspace.history?.[doc.id]?.dirty);
}

const hiddenNoticesKey = "figmify.hidden-image-notices";

function hiddenNotices(): string[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(hiddenNoticesKey) ?? "[]");
    return Array.isArray(saved) ? saved.filter((item) => typeof item === "string") : [];
  } catch {
    return [];
  }
}

const noticeOf = (project: string, file: string) => JSON.stringify([project, file]);

/** Whether the person dismissed the warning about the images of this file in this project. */
export const isImageNoticeHidden = (project: string, file: string) => hiddenNotices().includes(noticeOf(project, file));

export function hideImageNotice(project: string, file: string) {
  try {
    localStorage.setItem(hiddenNoticesKey, JSON.stringify([...new Set([noticeOf(project, file), ...hiddenNotices()])].slice(0, 100)));
  } catch {
    // It comes back the next time the project opens.
  }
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
