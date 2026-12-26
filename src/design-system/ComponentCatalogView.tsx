import { useMemo } from "react";
import { ComponentTemplates, type Part } from "./ComponentTemplates";
import { groupWorkbenchComponents } from "../lib/componentWorkbench";
import type { ComponentCatalog, DesignSystemProfile } from "../types";

interface ComponentCatalogViewProps {
  onUseInAgent: (text: string) => void;
  activeDesignSystem: DesignSystemProfile | null;
  catalog: ComponentCatalog;
  storageKey: string;
  section: string | null;
  onSection: (section: string) => void;
  templateName: string;
  onTemplateName: (name: string) => void;
  parts: Part[];
  onParts: (parts: Part[]) => void;
  /** The components themselves are browsed in Code Connect. */
  onBrowseComponents: () => void;
  registries?: React.ReactNode;
  toolkit?: React.ReactNode;
}

export function ComponentCatalogView({
  onUseInAgent,
  activeDesignSystem,
  catalog,
  storageKey,
  section,
  onSection,
  templateName,
  onTemplateName,
  parts,
  onParts,
  onBrowseComponents,
  registries,
  toolkit,
}: ComponentCatalogViewProps) {
  const sections = [...(registries ? ["Registries"] : []), "Templates", ...(toolkit ? ["Skills e MCPs"] : [])];
  // Without a choice, or when the chosen section stops being offered, show the first one.
  const view = section && sections.includes(section) ? section : sections[0];
  const components = useMemo(() => {
    const grouped = groupWorkbenchComponents(catalog.localComponents, activeDesignSystem);
    return [...grouped.designSystem, ...grouped.project];
  }, [catalog.localComponents, activeDesignSystem]);

  return (
    <section aria-label="Componentes" className="flex flex-1 flex-col overflow-hidden">
      <div className="flex flex-wrap items-center gap-3 border-b border-line bg-panel px-5 py-3">
        <h1 className="text-sm font-semibold text-ink">Catálogo</h1>
        <div role="group" aria-label="Seções de Componentes" className="flex rounded-lg bg-workspace p-1 text-xs">
          {sections.map((label) => (
            <button key={label} aria-pressed={view === label} onClick={() => onSection(label)}
              className="rounded-md px-3 py-1.5 font-medium text-muted aria-pressed:bg-selected aria-pressed:text-accent">
              {label}
            </button>
          ))}
        </div>
      </div>

      {view === "Registries" && registries}
      {view === "Templates" && (
        <div className="flex min-h-0 flex-1">
          <ComponentTemplates storageKey={storageKey} components={components} profile={activeDesignSystem}
            name={templateName} setName={onTemplateName} parts={parts} setParts={onParts}
            onUseInAgent={onUseInAgent} onAdd={onBrowseComponents} />
        </div>
      )}
      {view === "Skills e MCPs" && toolkit}
    </section>
  );
}
