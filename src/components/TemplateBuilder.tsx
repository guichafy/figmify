import { useEffect, useRef, useState } from "react";
import { Bot, FileUp, LoaderCircle, RefreshCw, ShieldAlert, WandSparkles } from "lucide-react";
import { PermissionActions } from "../agent/PermissionActions";
import { pathName, type PersonalTemplate, type ProfileOption, type TemplateDraft, type TemplateInput } from "../lib/projects";
import { api, pickFigFileDialog } from "../lib/tauri";
import type { AcpUiEvent, WorkspaceSnapshot } from "../types";
import { ProjectArt } from "./ProjectArt";
import { choice, DesignSystemSelect, label, previewPanel, primary, secondary, TemplateCanvas } from "./ProjectFields";

type Permission = Extract<AcpUiEvent, { eventType: "permission_request" }>;

interface Props {
  workspace: WorkspaceSnapshot;
  profiles: ProfileOption[];
  initialProfileId: string;
  busy: string;
  run: (status: string, action: () => Promise<void>) => Promise<void>;
  onSettings: () => void;
  onManageProfiles: () => void;
  onError: (message: string) => void;
  onCancel: () => void;
  onSaved: (template: PersonalTemplate) => void;
}

export function TemplateBuilder({ workspace, profiles, initialProfileId, busy, run, onSettings, onManageProfiles, onError, onCancel, onSaved }: Props) {
  const [name, setName] = useState("");
  const [selected, setSelected] = useState<string | null>(initialProfileId);
  const [origin, setOrigin] = useState<TemplateInput["origin"]>("agent");
  const [prompt, setPrompt] = useState("");
  const [file, setFile] = useState("");
  const [draft, setDraft] = useState<TemplateDraft | null>(null);
  const [generating, setGenerating] = useState(false);
  const [progress, setProgress] = useState("");
  const [permissions, setPermissions] = useState<Permission[]>([]);
  const cancelled = useRef(false);
  const review = useRef<HTMLDivElement>(null);
  const config = workspace.acpConfig;
  const profile = profiles.find(p => p.id === (selected ?? workspace.activeDesignSystemId))
    ?? profiles[0];

  useEffect(() => () => {
    if (draft) void api.discardTemplate(draft.id).catch(() => {});
  }, [draft]);
  useEffect(() => {
    if (permissions.length) review.current?.scrollIntoView({ block: "nearest" });
  }, [permissions]);

  function invalidate() {
    setDraft(null);
    onError("");
  }

  function receive(event: AcpUiEvent) {
    if (cancelled.current) return;
    if (event.eventType === "connected") {
      setProgress("Gerando a tela com " + profile.name + "…");
    } else if (event.eventType === "permission_request") {
      setPermissions(list => [...list, event]);
    } else if (event.eventType === "session_update" && event.tool_title) {
      setProgress(event.tool_title);
    }
  }

  async function respond(requestId: string, option: string | null) {
    try {
      await api.respondTemplatePermission(requestId, option);
      setPermissions(list => list.filter(p => p.request_id !== requestId));
    } catch (err) {
      onError(String(err));
    }
  }

  function generate() {
    void run("Gerando prévia…", async () => {
      invalidate();
      cancelled.current = false;
      setGenerating(true);
      setProgress("Conectando ao agente…");
      try {
        const next = await api.prepareTemplate(profile, { origin: "agent", prompt: prompt.trim() }, receive);
        if (cancelled.current) await api.discardTemplate(next.id);
        else setDraft(next);
      } catch (err) {
        if (!cancelled.current) throw err;
      } finally {
        setGenerating(false);
        setPermissions([]);
      }
    });
  }

  function chooseFile() {
    void run("Lendo arquivo do Figma…", async () => {
      const path = await pickFigFileDialog("Escolha um arquivo .fig para o template");
      if (!path) return;
      invalidate();
      setFile("");
      const next = await api.prepareTemplate(profile, { origin: "figma", path }, receive);
      setFile(path);
      if (!name.trim()) setName(pathName(path).replace(/\.fig$/i, "").slice(0, 80));
      setDraft(next);
    });
  }

  function save() {
    if (!draft) return;
    if (!name.trim()) return onError("Dê um nome ao template.");
    void run("Salvando template…", async () => {
      onSaved(await api.saveTemplate(draft.id, profile, name.trim()));
    });
  }

  return (
    <>
      <p className="mt-1 text-sm text-muted">Escolha a origem e o Design System do template. Você poderá usá-lo em vários projetos.</p>
      <div className="mt-6 grid items-start gap-7 md:grid-cols-2 md:gap-12">
        <fieldset disabled={!!busy} className="min-w-0 space-y-5">
          <div className="grid grid-cols-2 gap-2" role="group" aria-label="Origem do template">
            {(["agent", "figma"] as const).map(key =>
              <button key={key} type="button" aria-pressed={origin === key} className={choice + " h-11"}
                onClick={() => {
                  if (origin === key) return;
                  invalidate();
                  setOrigin(key);
                  setFile("");
                }}>
                {key === "agent" ? <><Bot size={17} />Agente de código</> : <><FileUp size={16} />Arquivo Figma</>}
              </button>
            )}
          </div>
          <div>
            <label className={label} htmlFor="template-name">Nome do template</label>
            <input id="template-name" className="project-field" placeholder="Ex. Acesso do cliente" required maxLength={80}
              value={name} onChange={event => { setName(event.target.value); onError(""); }} />
          </div>
          <DesignSystemSelect profiles={profiles} profile={profile} hasProject={!!workspace.targetRepoPath}
            onSelect={id => { if (origin === "agent") invalidate(); setSelected(id); }}
            onManage={() => { if (origin === "agent") invalidate(); setSelected(null); onManageProfiles(); }} />
          {origin === "agent" ? (
            <div>
              <label className={label} htmlFor="template-prompt">O que o agente deve criar?</label>
              <textarea id="template-prompt" className="project-field" rows={4} placeholder="Ex. Crie uma tela de login para celular com e-mail, senha e opção de recuperar o acesso."
                value={prompt} onChange={event => { invalidate(); setPrompt(event.target.value); }} />
              <div className="mt-2 flex items-baseline justify-between gap-3 text-xs">
                <span className="truncate text-muted">
                  {!config.attachMcpServer ? "Ative o servidor MCP para gerar a prévia." :
                    config.useMockAgent ? "Simulador local · layouts de exemplo" : pathName(config.binary)}
                </span>
                <button type="button" className="shrink-0 font-medium text-accent hover:underline" onClick={onSettings}>Configurar agente</button>
              </div>
            </div>
          ) : (
            <div>
              <label className={label} htmlFor="template-file">Arquivo do Figma</label>
              <button id="template-file" type="button" className="project-field" onClick={chooseFile} title={file}>
                <FileUp size={17} className="shrink-0 text-accent" />
                <span className="truncate">{file ? pathName(file) : "Selecionar arquivo .fig"}</span>
              </button>
              <p className="mt-2 text-xs leading-5 text-muted">O template guarda uma cópia de todas as páginas. O arquivo original e o visual das camadas são preservados.</p>
            </div>
          )}
          <div className="flex flex-wrap items-center gap-1">
            {draft || origin === "figma" ? (
              <button type="button" className={primary} onClick={save} disabled={!draft}>Salvar template</button>
            ) : (
              <button type="button" className={primary} onClick={generate} disabled={!prompt.trim() || !config.attachMcpServer}>
                <WandSparkles size={16} />Gerar prévia
              </button>
            )}
            {origin === "agent" && draft && (
              <button type="button" className={secondary} onClick={generate} disabled={!config.attachMcpServer}>
                <RefreshCw size={14} />Gerar de novo
              </button>
            )}
            <button type="button" className={secondary} onClick={onCancel}>Cancelar</button>
          </div>
        </fieldset>
        <div className={previewPanel}>
          {generating ? (
            <div ref={review} className="w-full space-y-3">
              {permissions.length ? permissions.map(p => (
                <div key={p.request_id} className="template-permission rounded-lg border border-line bg-panel p-4 text-left text-[13px] text-body shadow-control">
                  <p className="mb-3 flex items-center gap-2 font-medium text-ink"><ShieldAlert size={16} />O agente pede permissão</p>
                  <p className="break-words">{p.title}</p>
                  {p.description && <p className="mt-2 max-h-48 overflow-auto whitespace-pre-wrap break-words text-xs text-muted">{p.description}</p>}
                  <PermissionActions
                    permission={p}
                    respond={option => respond(p.request_id, option)}
                  />
                </div>
              )) : (
                <p role="status" className="flex flex-col items-center gap-3 break-words">
                  <LoaderCircle className="motion-safe:animate-spin" size={22} />{progress}
                </p>
              )}
              <button type="button" className={secondary} onClick={() => {
                cancelled.current = true;
                void api.cancelTemplateGeneration().catch(err => onError(String(err)));
              }}>Interromper geração</button>
            </div>
          ) : busy ? (
            <p role="status" className="flex items-center gap-2"><LoaderCircle className="motion-safe:animate-spin" size={18} />{busy}</p>
          ) : draft ? (
            <>
              <TemplateCanvas preview={draft.preview} />
              <p className="mt-2 max-w-full truncate text-xs">Será salvo com o perfil {profile.name} neste computador.</p>
            </>
          ) : (
            <>
              <ProjectArt mode={origin === "figma" ? "figma" : "template"} />
              <p className="mt-2 font-semibold text-ink">Prévia do template</p>
              <p className="mt-2 max-w-[36ch] text-[13px] leading-5">{origin === "figma"
                ? "Selecione um arquivo .fig para conferir a primeira camada visível."
                : "Descreva a tela e gere uma prévia. Você pode revisar o resultado antes de salvar."}</p>
            </>
          )}
        </div>
      </div>
    </>
  );
}
