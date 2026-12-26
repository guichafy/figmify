import { useLayoutEffect, useRef, useState } from "react";
import { ChevronDown, FileUp, FolderOpen } from "lucide-react";
import { DomSvgRenderer } from "../canvas/DomSvgRenderer";
import { designSystemOptions, shadcnLibrary } from "../lib/designSystems";
import { appDetails, fileSize, pathName, type FigPreview, type ProfileOption, type TemplatePreview } from "../lib/projects";
import type { DesignSystemProfile } from "../types";

export const primary = "inline-flex h-10 shrink-0 items-center justify-center gap-2 rounded-lg bg-action px-4 text-sm font-medium text-white enabled:hover:bg-action-hover";
export const secondary = "inline-flex h-9 items-center justify-center gap-2 rounded-lg px-3 text-sm font-medium text-body enabled:hover:bg-hover enabled:hover:text-ink";
export const choice = "flex items-center justify-center gap-2 rounded-lg border border-line bg-panel text-[13px] font-medium text-body hover:border-accent/60 aria-pressed:border-accent aria-pressed:bg-selected aria-pressed:text-accent";
export const label = "mb-2 block text-[13px] font-medium text-body";

/** A button that opens the system dialog. Its accessible name has the label and the current choice. */
export function PathField({ id, name, kind, path, empty, onPick }: {
  id: string;
  name: string;
  kind: "file" | "folder";
  path: string;
  empty: string;
  onPick: () => void;
}) {
  const Icon = kind === "file" ? FileUp : FolderOpen;
  return (
    <>
      <label id={`${id}-label`} className={label} htmlFor={id}>{name}</label>
      <button id={id} type="button" className="project-field" title={path} aria-labelledby={`${id}-label ${id}-value`} onClick={onPick}>
        <Icon size={17} className="shrink-0 text-accent" aria-hidden="true" />
        {kind === "file"
          ? <span id={`${id}-value`} className="truncate">{path ? pathName(path) : empty}</span>
          : <span className="truncate" dir="rtl"><bdi id={`${id}-value`}>{path || empty}</bdi></span>}
      </button>
    </>
  );
}

export const previewPanel = "project-preview figmify-canvas-grid flex min-h-[412px] min-w-0 flex-col items-center justify-center overflow-hidden rounded-xl border border-line p-4 text-center text-sm text-muted";

/** `profile` is null when the template carries its own, which is not known here. */
export function AppDetails({ profile }: { profile: DesignSystemProfile | null }) {
  const { tools, folders } = appDetails(profile);
  return (
    <div className="text-xs leading-5 text-muted">
      <p>O Figmify cria um app React e instala as dependências. A instalação usa a internet.</p>
      <details className="mt-1.5">
        <summary className="w-fit cursor-pointer rounded font-medium text-accent hover:underline">Ver detalhes</summary>
        <ul aria-label="Tecnologias" className="mt-2 flex flex-wrap gap-1.5">
          {tools.map(tool => <li key={tool} className="rounded-md border border-line bg-panel px-2 text-body">{tool}</li>)}
        </ul>
        <ul aria-label="Pastas principais" className="mt-2 space-y-0.5">
          {folders.map(({ path, use }) => <li key={path}><code className="font-mono text-body">{path}</code> · {use}</li>)}
        </ul>
      </details>
    </div>
  );
}

export function DesignSystemSelect({ profile, profiles, onSelect, onManage, hasProject }: {
  profile: ProfileOption;
  profiles: ProfileOption[];
  onSelect: (id: string) => void;
  onManage: () => void;
  hasProject: boolean;
}) {
  const { options, libraries } = designSystemOptions(profiles, profile.id);
  const library = shadcnLibrary(profile);
  return (
    <div>
      <div className="mb-2 flex items-center justify-between">
        <label className="text-[13px] font-medium text-body" htmlFor="project-ds">Design System</label>
        <button type="button" className="text-xs font-medium text-accent hover:underline" onClick={onManage}>
          {hasProject ? "Gerenciar no projeto atual" : "Gerenciar"}
        </button>
      </div>
      <div className="relative">
        <span className="pointer-events-none absolute top-4 left-3.5 size-2.5 rounded-full ring-1 ring-edge" style={{ backgroundColor: profile.brandColor }} />
        <select id="project-ds" value={profile.id} className="project-field" onChange={e => onSelect(e.target.value)}>
          {options.map(ds => <option key={ds.id} value={ds.id}>{ds.name}{ds.templateId ? " · Meus templates" : ""}</option>)}
        </select>
        <ChevronDown aria-hidden="true" className="pointer-events-none absolute right-3 top-3 text-muted" size={18} />
      </div>
      {library && libraries.length > 1 && (
        <details className="mt-2.5 text-xs text-muted">
          <summary className="w-fit cursor-pointer font-medium hover:text-ink">Opções avançadas</summary>
          <fieldset className="mt-3">
            <legend className={label}>Biblioteca inicial</legend>
            <div className="grid grid-cols-2 gap-2">
              {libraries.map(item => (
                <button key={item.id} type="button" aria-pressed={item.id === profile.id}
                  className={`${choice} h-9`} onClick={() => { if (item.id !== profile.id) onSelect(item.id); }}>
                  {item.label}
                </button>
              ))}
            </div>
            <p className="mt-1.5 leading-relaxed">Define os componentes iniciais. O Figmify detecta automaticamente outras bibliotecas no projeto.</p>
          </fieldset>
        </details>
      )}
    </div>
  );
}

export function TemplateCanvas({ preview }: { preview: TemplatePreview }) {
  const { frame, images, pageCount } = preview;
  const container = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(360);
  useLayoutEffect(() => {
    const resize = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    resize.observe(container.current!);
    return () => resize.disconnect();
  }, []);
  const zoom = Math.min(1, width / frame.width, 322 / frame.height);
  return (
    <div ref={container} className="w-full">
      <div className="relative mx-auto overflow-hidden text-left shadow-control"
        style={{ width: frame.width * zoom, height: frame.height * zoom }}>
        <DomSvgRenderer rootFrame={frame} images={images} zoom={zoom} pan={{ x: 0, y: 0 }}
          optimisticRect={null} editingTextNodeId={null} />
      </div>
      <p className="mt-4 truncate text-center text-xs" title={frame.name}>
        {frame.name} · {Math.round(frame.width)} × {Math.round(frame.height)} px
      </p>
      {pageCount > 1 && <p className="mt-1 text-center text-xs">Inclui todas as {pageCount} páginas.</p>}
    </div>
  );
}

/** The thumbnail that Figma saved, so the person knows that this is the right file before importing it. */
export function FigFileCard({ path, preview }: { path: string; preview: FigPreview }) {
  const name = pathName(path);
  const details = [fileSize(preview.bytes), preview.images > 0 && `${preview.images} ${preview.images === 1 ? "imagem" : "imagens"}`];
  return (
    <figure className="w-full max-w-[400px]">
      {preview.thumbnail
        ? <img src={preview.thumbnail} alt={`Miniatura de ${name}`} className="mx-auto max-h-60 rounded-lg border border-line bg-panel object-contain shadow-control" />
        : <p className="rounded-lg border border-dashed border-edge bg-panel px-4 py-10 text-[13px]">Este arquivo não traz miniatura.</p>}
      <figcaption className="mt-3">
        <span className="line-clamp-2 break-words font-semibold text-ink">{name}</span>
        <span className="mt-1 block text-xs">{details.filter(Boolean).join(" · ")}</span>
      </figcaption>
    </figure>
  );
}
