import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { confirm } from "@tauri-apps/plugin-dialog";
import {
  ArrowLeft, ChevronDown, ChevronRight, Clock3, FileUp, Folder, FolderOpen, LoaderCircle,
  Bot, Monitor, Plus, Settings, Smartphone, Tablet, Trash2, X,
} from "lucide-react";
import { shadcnLibrary } from "../lib/designSystems";
import { communityLink } from "../lib/community";
import { api, openExternalUrl, pickDirectoryDialog, pickFigFileDialog } from "../lib/tauri";
import {
  creationStatus, pathName, recentProjects, saveRecents, screenSizes, suggestedName, templateOptions, templateProfiles, unsavedDocuments,
  type FigPreview, type PersonalTemplate, type ProfileOption, type ProjectRequest, type ProjectSource, type ProjectTemplate, type TemplatePreview,
} from "../lib/projects";
import type { WorkspaceSnapshot } from "../types";
import { FigmifyBrand } from "../shell/TopBar";
import { ThemeSwitch } from "../shell/ThemeSwitch";
import { AppDetails, choice, DesignSystemSelect, FigFileCard, label, PathField, previewPanel, primary, secondary, TemplateCanvas } from "./ProjectFields";
import { CommunityCredit, CommunityLinkField, CommunitySteps } from "./CommunitySource";
import { TemplateBuilder } from "./TemplateBuilder";
import { ProjectArt } from "./ProjectArt";
import "./ProjectHome.css";

type Mode = ProjectSource["mode"];
type Preset = keyof typeof screenSizes;

const modes = [
  { mode: "blank", title: "Em branco", hint: "Comece com uma tela vazia no tamanho que escolher." },
  { mode: "template", title: "Usar template", hint: "Escolha uma tela pronta para o seu Design System." },
  { mode: "figma", title: "Importar do Figma", hint: "Escolha um arquivo .fig para editar uma cópia no novo projeto." },
] as const;
const devices = { desktop: Monitor, tablet: Tablet, mobile: Smartphone };

interface Props {
  workspace: WorkspaceSnapshot;
  currentPath: string | null;
  onResume: () => void;
  /** `imported` is a new project with a design that came from a `.fig`. */
  onStarted: (workspace: WorkspaceSnapshot, created: boolean, imported: boolean) => void;
  onSettings: () => void;
  onManageProfiles: () => void;
}

function ProjectPreview({ profile, template }: { profile: ProfileOption; template: ProjectTemplate }) {
  const [preview, setPreview] = useState<TemplatePreview | null>(null);
  const [error, setError] = useState(false);
  useEffect(() => {
    let cancelled = false;
    setError(false);
    setPreview(null);
    api.previewTemplate(profile.id, template).then(
      result => { if (!cancelled) setPreview(result); },
      () => { if (!cancelled) setError(true); },
    );
    return () => { cancelled = true; };
  }, [profile, template]);

  if (error) return <p role="alert">Não foi possível carregar a prévia.</p>;
  if (!preview) return <p role="status">Carregando prévia…</p>;
  return <TemplateCanvas preview={preview} />;
}

export function ProjectHome({ workspace, currentPath, onResume, onStarted, onSettings, onManageProfiles }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const [recents, setRecents] = useState(recentProjects);
  const [mode, setMode] = useState<Mode | null>(null);
  const [name, setName] = useState("");
  const [parent, setParent] = useState("");
  const [figmaPath, setFigmaPath] = useState("");
  const [figPreview, setFigPreview] = useState<FigPreview | null>(null);
  const [community, setCommunity] = useState({ link: "", author: "", license: "" });
  const [preset, setPreset] = useState<Preset>("desktop");
  const [template, setTemplate] = useState("");
  const [building, setBuilding] = useState(false);
  const [library, setLibrary] = useState<PersonalTemplate[]>([]);
  const [saved, setSaved] = useState("");
  const [selection, setSelection] = useState<string | null>(null);
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const errorRef = useRef<HTMLParagraphElement>(null);
  const profiles = useMemo(() => mode === "template" || building ? templateProfiles(workspace.designSystems, library)
    : workspace.designSystems, [workspace.designSystems, library, mode, building]);
  const activeProfile = profiles.find(p => p.id === workspace.activeDesignSystemId) ?? profiles[0];
  // A new app starts on Radix even when the open repository was detected as Base UI.
  const initialProfile = currentPath && shadcnLibrary(activeProfile)
    ? profiles.find(p => shadcnLibrary(p)?.primitives === "radix-ui") ?? activeProfile
    : activeProfile;
  const profile = profiles.find(p => p.id === selection) ?? initialProfile;
  const templates = useMemo(() => templateOptions(profile.id, workspace.designSystems, library),
    [profile.id, workspace.designSystems, library]);
  const activeTemplate = templates.find(t => t.id === template) ?? templates[0];
  const size = screenSizes[preset];

  useEffect(() => {
    let cancelled = false;
    api.listTemplates().then(
      items => { if (!cancelled) setLibrary(items); },
      err => { if (!cancelled) setError("Não foi possível ler seus templates. " + String(err)); },
    );
    return () => { cancelled = true; };
  }, []);

  // Keep the current editor mounted but inert, including its global canvas shortcuts.
  useLayoutEffect(() => {
    const element = dialog.current!;
    element.showModal();
    return () => element.close();
  }, []);
  useLayoutEffect(() => {
    dialog.current?.scrollTo(0, 0);
    heading.current?.focus({ preventScroll: true });
  }, [mode, building]);

  useLayoutEffect(() => {
    if (error) errorRef.current?.scrollIntoView({ block: "nearest" });
  }, [error]);

  function navigate(next: Mode | null) {
    setError("");
    setSaved("");
    setBuilding(false);
    setMode(next);
  }

  function buildTemplate() {
    setError("");
    setSaved("");
    setBuilding(true);
  }

  function selectTemplate(item: PersonalTemplate) {
    navigate("template");
    setSelection(item.profileId);
    setTemplate(item.id);
  }

  function removeTemplate(item: PersonalTemplate) {
    void run("Removendo template…", async () => {
      if (!await confirm(
        `Design System · ${item.profileName}\n\nO arquivo original e os projetos criados com este template serão mantidos.`,
        { title: `Excluir o template “${item.name}”?`, kind: "warning", okLabel: "Excluir", cancelLabel: "Cancelar" },
      )) return;
      await api.removeTemplate(item.id);
      setLibrary(items => items.filter(t => t.id !== item.id));
      if (template === item.id) setTemplate("");
    });
  }

  async function run(status: string, action: () => Promise<void>) {
    if (busy) return;
    setError("");
    setBusy(status);
    try {
      await action();
    } catch (err) {
      setError(String(err).replace(/^Invalid input: /, ""));
    } finally {
      setBusy("");
    }
  }

  async function start(request: ProjectRequest) {
    const unsaved = unsavedDocuments(workspace);
    if (unsaved.length && !await confirm(
      `Há arquivos sem salvar no projeto atual. Se continuar, as alterações serão perdidas.\n\n${unsaved.map(d => d.name).join("\n")}`,
      { title: "Trocar de projeto?", kind: "warning", okLabel: "Descartar e continuar", cancelLabel: "Cancelar" },
    )) return;
    const next = await api.startProject(request, step => {
      if (request.kind === "create") setBusy(creationStatus(step, request.source.mode));
    });
    if (next.targetRepoPath) saveRecents([next.targetRepoPath, ...recents]);
    const created = request.kind === "create";
    onStarted(next, created, created && request.source.mode === "figma");
  }

  function openProject(recent?: string) {
    void run("Abrindo projeto…", async () => {
      const path = recent ?? await pickDirectoryDialog("Abrir pasta do projeto");
      if (!path) return;
      if (path === currentPath) return onResume();
      await start({ kind: "open", path });
    });
  }

  function pickFigma() {
    void run("Selecionando arquivo…", async () => {
      const path = await pickFigFileDialog("Importar cópia de um arquivo do Figma");
      if (!path) return;
      const preview = await api.previewFigFile(path);
      setFigmaPath(path);
      setFigPreview(preview);
      // A name that came from the previous file gives way to the new one.
      if (!name.trim() || name === suggestedName(figmaPath)) setName(suggestedName(path));
    });
  }

  function createProject() {
    if (!mode) return;
    const { link, author, license } = community;
    const url = communityLink(link);
    if (mode === "figma" && link.trim() && !url) return setError("Confira o Link da Community ou apague o endereço.");
    if (mode === "figma" && !figmaPath) return setError("Escolha um arquivo .fig para importar.");
    if (!name.trim()) return setError("Dê um nome ao projeto.");
    if (!parent) return setError("Escolha onde criar a pasta do projeto.");
    const source: ProjectSource = mode === "template" ? { mode, template: activeTemplate.value }
      : mode === "figma" ? { mode, path: figmaPath, ...(url && { origin: { title: suggestedName(figmaPath), url, author, license } }) }
      : { mode, preset };
    void run("Criando projeto…", () => start({
      kind: "create", name: name.trim(), parent, profileId: profile.id, source,
    }));
  }

  const status = (
    <p role="status" className="flex min-w-0 items-center gap-2 text-sm text-body">
      <LoaderCircle className="shrink-0 motion-safe:animate-spin" size={16} aria-hidden="true" />{busy}
    </p>
  );

  return (
    <dialog ref={dialog} className="project-home figmify-scroll" aria-labelledby="projects-title"
      onCancel={event => {
        event.preventDefault();
        if (busy) return;
        if (building) navigate(mode);
        else if (mode) navigate(null);
        else if (currentPath) onResume();
      }}>
      <header className="flex h-16 items-center justify-between gap-2 border-b border-line bg-panel px-4 sm:px-7">
        <FigmifyBrand />
        <div className="flex min-w-0 items-center gap-2">
          {currentPath && (
            <button type="button" disabled={!!busy} onClick={onResume} className={secondary} title={currentPath}>
              <ArrowLeft size={15} aria-hidden="true" />Voltar ao editor
            </button>
          )}
          <ThemeSwitch />
          <button type="button" className="rounded-lg p-2 text-body hover:bg-hover" disabled={!!busy}
            onClick={onSettings} title="Configurações" aria-label="Configurações">
            <Settings size={18} aria-hidden="true" />
          </button>
        </div>
      </header>
      <main className="project-body">
        <fieldset disabled={!!busy && !building} className="min-w-0">
          {building ? (
            <>
              <button type="button" className={secondary + " -ml-3"} disabled={!!busy} onClick={() => navigate(mode)}>
                <ArrowLeft size={16} aria-hidden="true" />{mode ? "Criar com template" : "Projetos"}
              </button>
              <h1 ref={heading} tabIndex={-1} id="projects-title" className="mt-3 text-[28px] font-semibold tracking-[-0.035em]">Criar template</h1>
              <TemplateBuilder workspace={workspace} profiles={profiles} initialProfileId={profile.id} busy={busy} run={run}
                onSettings={onSettings} onManageProfiles={onManageProfiles} onError={setError}
                onCancel={() => navigate(mode)}
                onSaved={item => {
                  setLibrary(items => [...items, item].sort((a, b) => a.name.localeCompare(b.name)));
                  selectTemplate(item);
                  setSaved(item.id);
                }} />
            </>
          ) : !mode ? (
            <>
              <div className="flex flex-wrap items-center justify-between gap-4">
                <div>
                  <h1 ref={heading} tabIndex={-1} id="projects-title" className="text-[34px] font-semibold tracking-[-0.04em]">Projetos</h1>
                  <p className="mt-1 text-sm text-muted">Abra uma pasta existente ou escolha como criar seu projeto no Figmify.</p>
                </div>
                <button className={primary} onClick={() => openProject()}>
                  <FolderOpen size={17} aria-hidden="true" /> Abrir projeto
                </button>
              </div>
              <section className="mt-10" aria-labelledby="create-title">
                <h2 id="create-title" className="mb-3 text-base font-semibold tracking-tight">Criar projeto</h2>
                <div className="grid gap-4 sm:grid-cols-3">
                  {modes.map(option => (
                    <button key={option.mode} type="button" onClick={() => navigate(option.mode)}
                      className="group overflow-hidden rounded-xl border border-line bg-panel text-left transition-colors hover:border-accent focus-visible:border-accent">
                      <ProjectArt mode={option.mode} />
                      <span className="block px-5 py-4">
                        <span className="flex items-center justify-between gap-2 text-base font-semibold tracking-tight group-hover:text-accent">
                          {option.title}<ChevronRight size={16} className="text-muted group-hover:text-accent" aria-hidden="true" />
                        </span>
                        <span className="mt-1 block text-[13px] leading-5 text-muted">{option.hint}</span>
                      </span>
                    </button>
                  ))}
                </div>
              </section>
              <section className="mt-8" aria-labelledby="templates-title">
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-line pb-2">
                  <h2 id="templates-title" className="text-base font-semibold tracking-tight">Meus templates</h2>
                  <button type="button" className="inline-flex h-8 items-center gap-1.5 rounded-lg px-2 text-[13px] font-medium text-accent hover:bg-selected" onClick={buildTemplate}>
                    <Plus size={15} aria-hidden="true" />Criar template
                  </button>
                </div>
                {library.length === 0 ? (
                  <p className="py-4 text-[13px] text-muted">Crie um template com o agente de código ou com um arquivo .fig e vincule-o a um Design System.</p>
                ) : (
                  <div className="figmify-scroll max-h-56 overflow-y-auto">
                    {library.map(item => (
                      <div key={item.id} className="flex items-center gap-2 border-b border-line py-1">
                        <button type="button" className="flex min-w-0 flex-1 items-center gap-3 rounded-lg px-2 py-3 text-left text-sm hover:bg-hover"
                          onClick={() => selectTemplate(item)} aria-label={`Criar projeto com ${item.name} · ${item.profileName} · ${item.origin === "agent" ? "Agente de código" : "Arquivo Figma"}`}>
                          {item.origin === "agent" ? <Bot size={18} aria-label="Agente de código" className="shrink-0 text-component" />
                            : <FileUp size={17} aria-label="Arquivo Figma" className="shrink-0 text-component" />}
                          <span className="flex-1 truncate font-medium">{item.name}</span>
                          <span className="flex max-w-[44%] items-center gap-1.5 text-xs text-muted">
                            <span className="size-2 shrink-0 rounded-full ring-1 ring-edge" style={{ backgroundColor: item.brandColor }} />
                            <span className="truncate">{item.profileName}</span>
                          </span>
                          <ChevronRight size={15} className="shrink-0 text-muted" />
                        </button>
                        <button type="button" aria-label={`Excluir template ${item.name} de ${item.profileName}`} title="Excluir template" onClick={() => removeTemplate(item)}
                          className="rounded-md p-2 text-muted hover:bg-hover hover:text-danger"><Trash2 size={15} /></button>
                      </div>
                    ))}
                  </div>
                )}
              </section>
              <section className="mt-7" aria-labelledby="recent-title">
                <h2 id="recent-title" className="border-b border-line pb-3 text-base font-semibold tracking-tight">Projetos recentes</h2>
                {recents.length === 0 ? (
                  <p className="flex items-center gap-2.5 py-5 text-[13px] text-muted">
                    <Clock3 size={16} aria-hidden="true" /> Os projetos que você abrir ou criar neste computador aparecerão aqui.
                  </p>
                ) : recents.map(path => (
                  <div key={path} className="flex items-center gap-2 border-b border-line py-1 text-sm">
                    <button className="flex min-w-0 flex-1 items-center gap-3 rounded-lg px-2 py-3 text-left hover:bg-hover" title={path}
                      onClick={() => openProject(path)}>
                      <Folder size={18} aria-hidden="true" className="shrink-0 text-accent" />
                      <span className="max-w-[45%] truncate font-medium">{pathName(path)}</span>
                      <span className="flex-1 truncate text-xs text-muted" dir="rtl"><bdi>{path}</bdi></span>
                      {path === currentPath && <span className="text-xs font-medium text-accent">Em uso</span>}
                    </button>
                    <button className="shrink-0 rounded-md p-2 text-muted hover:bg-hover hover:text-ink"
                      aria-label={`Remover ${pathName(path)} dos recentes`} title="Remover dos recentes"
                      onClick={() => {
                        const remaining = recents.filter(other => other !== path);
                        setRecents(remaining);
                        saveRecents(remaining);
                      }}>
                      <X size={15} aria-hidden="true" />
                    </button>
                  </div>
                ))}
              </section>
            </>
          ) : (
            <>
              <button className="-ml-3 flex items-center gap-2 rounded-lg px-3 py-1.5 text-sm text-muted hover:bg-hover hover:text-ink"
                type="button" onClick={() => navigate(null)}>
                <ArrowLeft size={16} aria-hidden="true" /> Projetos
              </button>
              <h1 ref={heading} tabIndex={-1} id="projects-title" className="mt-3 text-[28px] font-semibold tracking-[-0.035em]">
                {mode === "blank" ? "Projeto em branco" : mode === "template" ? "Criar com template" : "Importar do Figma"}
              </h1>
              {saved && saved === activeTemplate.id && (
                <p role="status" className="mt-2 text-sm text-body">Template salvo em <strong>Meus templates</strong>. Crie o projeto agora ou volte a Projetos para usá-lo depois.</p>
              )}
              <form noValidate className="mt-6 grid items-start gap-7 md:grid-cols-2 md:gap-12"
                onSubmit={event => { event.preventDefault(); createProject(); }}>
                <div className="min-w-0 space-y-5">
                  {mode === "figma" && (
                    <>
                      <CommunityLinkField value={community} onChange={setCommunity}
                        onOpen={url => void openExternalUrl(url).catch(err => setError("Não foi possível abrir o navegador. " + String(err)))} />
                      <div>
                        <PathField id="project-file" name="Arquivo do Figma" kind="file" path={figmaPath} empty="Selecionar arquivo .fig" onPick={pickFigma} />
                      </div>
                      <CommunityCredit value={community} onChange={setCommunity} />
                    </>
                  )}
                  <div>
                    <label className={label} htmlFor="project-name">Nome do projeto</label>
                    <input id="project-name" required className="project-field" placeholder="Ex. Portal do cliente"
                      value={name} onChange={e => { setName(e.target.value); setError(""); }} />
                  </div>
                  <div>
                    <PathField id="project-location" name="Local da nova pasta" kind="folder" path={parent} empty="Escolher pasta de destino"
                      onPick={() => void run("Selecionando pasta…", async () => {
                        const path = await pickDirectoryDialog("Onde criar a pasta do projeto?");
                        if (path) setParent(path);
                      })} />
                    <p className="mt-1.5 break-words text-xs text-muted">
                      {name.trim() ? <>O projeto será criado na nova pasta <strong className="font-medium">{name.trim()}</strong>.</> : "O Figmify criará uma pasta com o nome do projeto."}
                    </p>
                  </div>
                  <DesignSystemSelect profile={profile} profiles={profiles} hasProject={!!currentPath}
                    onSelect={id => { setSelection(id); setTemplate(""); setSaved(""); }}
                    onManage={() => { setSelection(null); setTemplate(""); setSaved(""); onManageProfiles(); }} />
                  {mode === "blank" && (
                    <fieldset>
                      <legend className={label}>Tamanho da tela</legend>
                      <div className="grid grid-cols-3 gap-2">
                        {(Object.keys(screenSizes) as Preset[]).map(key => {
                          const Icon = devices[key];
                          return <button key={key} type="button" aria-pressed={preset === key} onClick={() => setPreset(key)} className={`${choice} h-10`}>
                            <Icon size={16} aria-hidden="true" />{screenSizes[key].label}
                          </button>;
                        })}
                      </div>
                    </fieldset>
                  )}
                  {mode === "template" && (
                    <div>
                      <div className="mb-2 flex items-center justify-between">
                        <label htmlFor="project-template" className="text-[13px] font-medium text-body">Template</label>
                        <button type="button" onClick={buildTemplate} className="inline-flex items-center gap-1 text-xs font-medium text-accent hover:underline">
                          <Plus size={13} />Criar template
                        </button>
                      </div>
                      <div className="relative">
                        <select id="project-template" className="project-field" value={activeTemplate.id}
                          onChange={e => { setTemplate(e.target.value); setSaved(""); }}>
                          {[true, false].map(personal => {
                            const options = templates.filter(t => !!t.personal === personal);
                            return options.length > 0 && <optgroup key={String(personal)} label={personal ? "Meus templates" : "Incluídos"}>
                              {options.map(item => <option key={item.id} value={item.id}>{item.label}</option>)}
                            </optgroup>;
                          })}
                        </select>
                        <ChevronDown aria-hidden="true" className="pointer-events-none absolute right-3 top-3 text-muted" size={18} />
                      </div>
                      {activeTemplate.personal && (
                        <p className="mt-1.5 break-words text-xs text-muted">Usa a configuração de {activeTemplate.personal.profileName} salva com o template.</p>
                      )}
                    </div>
                  )}
                  <div className="flex items-center gap-2 pt-1">
                    <button type="submit" className={primary}>Criar projeto</button>
                    {!busy && <button type="button" className={secondary} onClick={() => navigate(null)}>Cancelar</button>}
                    {busy && status}
                  </div>
                  <AppDetails profile={mode === "template" && activeTemplate.personal ? null
                    : workspace.designSystems.find(p => p.id === profile.id) ?? null} />
                </div>
                <div className={previewPanel}>
                  {mode === "template" && <ProjectPreview profile={profile} template={activeTemplate.value} />}
                  {mode === "blank" && <>
                    <div className="rounded-sm bg-[#0f121a] shadow-control"
                      style={{ aspectRatio: `${size.width}/${size.height}`, width: Math.min(300, 276 * size.width / size.height), maxWidth: "95%" }} />
                    <p className="mt-4 text-xs">{size.label} · {size.width} × {size.height} px</p>
                  </>}
                  {mode === "figma" && !figPreview && communityLink(community.link) ? <CommunitySteps /> : mode === "figma" && <>
                    {figPreview ? <FigFileCard path={figmaPath} preview={figPreview} /> : <ProjectArt mode="figma" />}
                    <p className={`max-w-[30ch] font-semibold text-ink ${figPreview ? "mt-5" : "mt-2"}`}>O arquivo original fica intacto.</p>
                    <p className="mt-2 max-w-[33ch] text-[13px] leading-5">
                      {!figPreview && "Salve uma cópia local no Figma e selecione o arquivo .fig. "}Você vai editar uma cópia na nova pasta.
                    </p>
                  </>}
                </div>
              </form>
            </>
          )}
        </fieldset>
        {busy && !building && !mode && <div className="mt-4">{status}</div>}
        {error && <p ref={errorRef} role="alert" className="mt-4 break-words rounded-lg border border-danger/25 bg-danger/5 px-4 py-3 text-sm text-danger">{error}</p>}
      </main>
    </dialog>
  );
}
