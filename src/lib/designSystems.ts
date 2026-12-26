import type { ComponentLibraries, ComponentLibrary, DesignSystemProfile, DetectedShadcnConfig } from "../types";

type Profile = Pick<DesignSystemProfile, "id" | "name"> &
  Partial<Pick<DesignSystemProfile, "spec" | "primitives" | "isBuiltin">>;

const libraries = [
  { id: "shadcn-ui", primitives: "radix-ui", label: "Radix UI", legacy: "shadcn/ui (Default)" },
  { id: "shadcn-base-ui", primitives: "base-ui", label: "Base UI", legacy: "shadcn/ui · Base UI" },
];

// Templates keep their original profile ID. Never merge a renamed or repurposed profile
// with the bundled choices, even if it was originally built in.
export function shadcnLibrary(profile: Profile) {
  return libraries.find(lib =>
    profile.id === lib.id && profile.isBuiltin !== false &&
    (profile.name === "shadcn/ui" || profile.name === lib.legacy) &&
    (!profile.spec || profile.spec === "shadcn-registry") &&
    (!profile.primitives || profile.primitives === lib.primitives)
  );
}

export function designSystemOptions<T extends Profile>(profiles: T[], selectedId: string) {
  const variants = profiles.filter(p => shadcnLibrary(p));
  const selected = variants.find(p => p.id === selectedId) ?? variants.find(p => p.id === "shadcn-ui") ?? variants[0];
  const options = profiles.flatMap(p => {
    if (!shadcnLibrary(p)) return [p];
    return p === variants[0] ? [{ ...selected, name: "shadcn/ui" }] : [];
  });
  return { options, libraries: libraries.filter(lib => variants.some(p => p.id === lib.id)) };
}

export const libraryNames = { radix: "Radix UI", base: "Base UI", aria: "React Aria" };

export function detectedLibraries(scan?: ComponentLibraries, config?: DetectedShadcnConfig | null) {
  const files = Object.entries(scan?.byFile ?? {});
  return (Object.keys(libraryNames) as ComponentLibrary[]).flatMap(id => {
    const paths = files.filter(([, imports]) => imports.includes(id)).map(([path]) => path);
    const declared = scan?.declared.includes(id);
    const configured = config?.base === id;
    if (!paths.length && !declared && !configured) return [];
    const sources = [
      paths.length ? `${paths.length} ${paths.length === 1 ? "arquivo" : "arquivos"}` : "",
      declared ? "package.json" : "",
      configured ? "components.json" : "",
    ].filter(Boolean);
    return [{ id, label: libraryNames[id], sources, paths }];
  });
}
