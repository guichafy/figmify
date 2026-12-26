import { commands } from "../lib/commands";
import { useRef, useState, type ReactNode } from "react";
import logo from "../assets/figmify.svg";
import {
  CodeXml,
  Check,
  ChevronDown,
  ClipboardPaste,
  FolderGit2,
  FolderOpen,
  Frame,
  Library,
  Plus,
  Settings,
  Search,
  type LucideIcon,
} from "lucide-react";
import { designSystemOptions, shadcnLibrary } from "../lib/designSystems";
import { ThemeSwitch } from "./ThemeSwitch";
import type { DesignSystemProfile, StudioTab } from "../types";
import type { AgentController } from "../agent/useAgent";

interface TopBarProps {
  onCommands: () => void;
  activeTab: StudioTab;
  onSelectTab: (tab: StudioTab) => void;
  designSystems: DesignSystemProfile[];
  activeDesignSystem: DesignSystemProfile | null;
  onSelectDesignSystem: (profileId: string) => void;
  onOpenDesignSystemsManager: () => void;
  targetRepoPath: string | null;
  canvas: AgentController;
  code: AgentController;
  runProject: ReactNode;
  onProjects: () => void;
  onOpenScreenFig: () => void;
  onOpenDsFig: () => void;
  onOpenClipboardModal: () => void;
  onSelectRepo: () => void;
  onOpenSettings: () => void;
}

const NAV_ITEMS: { id: StudioTab; label: string; icon: LucideIcon }[] = [
  { id: "canvas", label: "Canvas & IR", icon: Frame },
  { id: "code", label: "Code", icon: CodeXml },
];

export function FigmifyBrand() {
  return (
    <div className="flex shrink-0 items-center gap-2.5 text-[18px] font-semibold tracking-[-0.04em] text-ink">
      <img src={logo} alt="" className="size-7 rounded-[7px]" />
      <span>Figmify</span>
    </div>
  );
}

const toolButton = "flex h-8 items-center justify-center gap-1.5 rounded-lg px-2 text-xs font-medium text-body hover:bg-hover hover:text-ink";

export function TopBar({
  activeTab,
  onSelectTab,
  designSystems,
  activeDesignSystem,
  onSelectDesignSystem,
  onOpenDesignSystemsManager,
  targetRepoPath,
  canvas,
  code,
  runProject,
  onProjects,
  onCommands,
  onOpenScreenFig,
  onOpenDsFig,
  onOpenClipboardModal,
  onSelectRepo,
  onOpenSettings,
}: TopBarProps) {
  const { options } = designSystemOptions(designSystems, activeDesignSystem?.id ?? "");
  const agentBusy = canvas.busy || code.busy;
  const [dsMenuOpen, setDsMenuOpen] = useState(false);

  const dsTrigger = useRef<HTMLButtonElement>(null);

  const repoLabel = targetRepoPath
    ? targetRepoPath.split(/[\\/]/).filter(Boolean).at(-1) || targetRepoPath
    : "Repositório";

  return (
    <header className="relative z-40 flex h-14 shrink-0 items-center gap-3 border-b border-line bg-panel px-4">
      <div className="flex min-w-0 items-center gap-3 xl:gap-5">
        <button type="button" onClick={onProjects} disabled={agentBusy}
          className="flex shrink-0 items-center gap-2 rounded-lg py-1 pr-1.5 text-xs font-medium text-body hover:bg-hover hover:text-ink"
          title={agentBusy ? "Aguarde o agente para trocar de projeto" : "Projetos do Figmify — abrir ou criar um projeto"}>
          <img src={logo} alt="" className="size-7 rounded-[7px]" />
          {commands.projects.label}
        </button>
        <span className="h-5 w-px shrink-0 bg-line" aria-hidden="true" />

        <div
          className="relative -mx-2 min-w-0"
          onBlur={(event) => {
            if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) setDsMenuOpen(false);
          }}
          onKeyDown={(event) => {
            if (event.key === "Escape" && dsMenuOpen) {
              event.stopPropagation();
              setDsMenuOpen(false);
              dsTrigger.current?.focus();
            }
          }}
        >
          <button
            ref={dsTrigger}
            type="button"
            disabled={agentBusy}
            aria-expanded={dsMenuOpen}
            onClick={(event) => {
              // WebKit does not focus buttons on pointer clicks.
              event.currentTarget.focus();
              setDsMenuOpen((v) => !v);
            }}
            className="flex min-h-8 max-w-full items-center gap-2 rounded-lg px-2 text-xs font-medium text-body hover:bg-surface aria-expanded:bg-surface"
            title="Trocar Design System do projeto"
          >
            <span
              className="h-2.5 w-2.5 shrink-0 rounded-full ring-1 ring-edge"
              style={{
                backgroundColor: activeDesignSystem?.brandColor ?? "#6366F1",
              }}
              aria-hidden="true"
            />
            <span className="max-w-28 truncate xl:max-w-36" title={activeDesignSystem?.name}>
              {activeDesignSystem?.name ?? "Design System"}
            </span>
            <ChevronDown className="h-3.5 w-3.5 shrink-0 text-muted" aria-hidden="true" />
          </button>

          {dsMenuOpen && (
            <>
              <div
                aria-hidden="true"
                onClick={() => setDsMenuOpen(false)}
                className="fixed inset-0 z-40"
              />
              <div className="absolute left-0 top-10 z-50 w-72 rounded-xl border border-line bg-panel p-1.5 shadow-popover">
                <div className="px-2.5 py-1.5 text-[10px] font-semibold text-muted">
                  Design Systems ({options.length})
                </div>

                <div className="max-h-[60vh] space-y-0.5 overflow-y-auto">
                  {options.map((ds) => {
                    const isActive = ds.id === activeDesignSystem?.id;
                    return (
                      <button
                        key={ds.id}
                        type="button"
                        onClick={() => {
                          // Also the active one, which gives up a switch still being checked. The
                          // focus leaves the menu first, so a question can return it.
                          dsTrigger.current?.focus();
                          setDsMenuOpen(false);
                          onSelectDesignSystem(ds.id);
                        }}
                        className={`flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-xs transition-colors ${
                          isActive
                            ? "bg-selected text-accent"
                            : "text-body hover:bg-surface"
                        }`}
                      >
                        <div className="flex min-w-0 items-center gap-2">
                          <span
                            className="h-2.5 w-2.5 shrink-0 rounded-full ring-1 ring-edge"
                            style={{ backgroundColor: ds.brandColor }}
                          />
                          <div className="min-w-0">
                            <div className="truncate font-semibold">{ds.name}</div>
                            <div className="truncate font-mono text-[10px] text-muted">
                              {shadcnLibrary(ds) ? "Detecção automática" : `${ds.spec} · ${ds.primitives}`} · {ds.codeConnect.entries.length} connect
                            </div>
                          </div>
                        </div>
                        {isActive && (
                          <Check className="h-3.5 w-3.5 shrink-0 text-success" aria-hidden="true" />
                        )}
                      </button>
                    );
                  })}
                </div>

                <div className="my-1.5 border-t border-line" />

                <button
                  type="button"
                  onClick={() => {
                    setDsMenuOpen(false);
                    onOpenDesignSystemsManager();
                  }}
                  className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-accent hover:bg-accent/15"
                >
                  <Plus className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Criar / Gerenciar Design Systems...</span>
                </button>
              </div>
            </>
          )}
        </div>
      </div>

      {/* Beside the left group, which keeps its width: the main button changes its text while a project runs. */}
      <nav aria-label="Áreas do projeto" className="flex h-full shrink-0 items-stretch gap-1 min-[1400px]:gap-2">
        {NAV_ITEMS.map(({ id, label, icon: Icon }) => {
          const agent = id === "canvas" ? canvas : id === "code" ? code : null;
          const pending = !!agent?.permissions.length;
          return (
            <button
              key={id}
              type="button"
              aria-current={activeTab === id ? "page" : undefined}
              onClick={() => onSelectTab(id)}
              className="group relative flex items-center gap-1.5 px-2 text-xs font-medium whitespace-nowrap text-muted hover:text-ink aria-[current=page]:text-accent min-[1400px]:px-2.5 xl:text-[13px]"
            >
              <Icon className="hidden size-4 min-[1350px]:block" strokeWidth={1.8} aria-hidden="true" />
              {label}
              {pending ? <span className="text-warning">· Permissão</span> :
                agent && (agent.busy || agent.session.connected) && (
                  <span title={agent.busy ? "Em execução" : "Agente conectado"} className={`size-1.5 rounded-full ${agent.busy ? "motion-safe:animate-pulse bg-accent" : "bg-success"}`} />
                )}
              <span className="absolute inset-x-1 bottom-0 h-0.5 rounded-t bg-transparent group-hover:bg-edge group-aria-[current=page]:bg-accent" />
            </button>
          );
        })}
      </nav>

      <div className="ml-auto flex shrink-0 items-center gap-1.5">
        {runProject}
        <div className="flex items-center">
          <button type="button" onClick={onOpenScreenFig} className={toolButton} aria-label={commands.open.label} title="Abrir arquivo .fig de tela">
            <FolderOpen size={16} aria-hidden="true" />
            <span className="hidden xl:inline">Abrir .fig</span>
          </button>
          <button
            type="button"
            onClick={onOpenDsFig}
            className={toolButton}
            aria-label={commands.library.label}
            title="Abrir biblioteca de Design System (.fig)"
          >
            <Library size={16} aria-hidden="true" />
            <span className="hidden 2xl:inline">+ DS .fig</span>
          </button>
          <button
            type="button"
            onClick={onOpenClipboardModal}
            className={toolButton}
            aria-label={commands.paste.label}
            title="Colar do Figma (Cmd+V)"
          >
            <ClipboardPaste size={16} aria-hidden="true" />
            <span className="hidden 2xl:inline">Colar</span>
          </button>
        </div>

        <button
          type="button"
          disabled={agentBusy}
          onClick={onSelectRepo}
          className={`${toolButton} border border-line`}
          title={targetRepoPath ? `Trocar repositório de código · ${targetRepoPath}` : "Selecionar repositório do projeto"}
        >
          <FolderGit2 size={15} aria-hidden="true" />
          <span className="max-w-20 truncate xl:max-w-28">{repoLabel}</span>
        </button>
        <span className="mx-1 h-5 w-px bg-line" aria-hidden="true" />
        <button type="button" className={toolButton} onClick={onCommands} aria-label="Paleta de comandos" title="Paleta de comandos (⌘K / Ctrl+K)">
          <Search size={15} aria-hidden="true" />
        </button>
        <ThemeSwitch />
        <button
          type="button"
          disabled={agentBusy}
          onClick={onOpenSettings}
          aria-label="Configurações do Harness ACP e Workspace"
          title="Configurações"
          className={toolButton}
        >
          <Settings size={17} aria-hidden="true" />
        </button>
      </div>
    </header>
  );
}
