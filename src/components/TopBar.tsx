import { useState } from "react";
import {
  Bot,
  Check,
  ChevronDown,
  ClipboardPaste,
  FolderGit2,
  FolderOpen,
  Layers,
  Library,
  Plus,
  Settings,
  Sparkles,
} from "lucide-react";
import type { AcpSessionInfo, DesignSystemProfile, StudioTab } from "../types";

interface TopBarProps {
  activeTab: StudioTab;
  onSelectTab: (tab: StudioTab) => void;
  designSystems: DesignSystemProfile[];
  activeDesignSystem: DesignSystemProfile | null;
  onSelectDesignSystem: (profileId: string) => void;
  onOpenDesignSystemsManager: () => void;
  targetRepoPath: string | null;
  acpSession: AcpSessionInfo;
  onOpenScreenFig: () => void;
  onOpenDsFig: () => void;
  onOpenClipboardModal: () => void;
  onSelectRepo: () => void;
  onOpenSettings: () => void;
}

const NAV_ITEMS: { id: StudioTab; label: string }[] = [
  { id: "canvas", label: "Canvas & IR" },
  { id: "code-connect", label: "Code Connect" },
  { id: "storybook", label: "Storybook & Workbench" },
  { id: "tokens", label: "Design Tokens" },
  { id: "agent", label: "Devin ACP" },
];

export function TopBar({
  activeTab,
  onSelectTab,
  designSystems,
  activeDesignSystem,
  onSelectDesignSystem,
  onOpenDesignSystemsManager,
  targetRepoPath,
  acpSession,
  onOpenScreenFig,
  onOpenDsFig,
  onOpenClipboardModal,
  onSelectRepo,
  onOpenSettings,
}: TopBarProps) {
  const [dsMenuOpen, setDsMenuOpen] = useState(false);

  const repoLabel = targetRepoPath
    ? targetRepoPath.split("/").filter(Boolean).slice(-1)[0] || targetRepoPath
    : "Selecionar repo";

  return (
    <header className="relative z-40 flex h-13 shrink-0 items-center justify-between gap-2.5 border-b border-[var(--ff-border)] bg-[var(--ff-panel)] px-3.5">
      <div className="flex items-center gap-3">
        <div className="flex items-center gap-2">
          <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-gradient-to-br from-indigo-500 via-violet-500 to-sky-400 text-white shadow-sm">
            <Sparkles className="h-4 w-4" aria-hidden="true" />
          </div>
          <div className="hidden leading-tight xl:block">
            <span className="text-sm font-semibold tracking-tight text-slate-100">
              FigForge
            </span>
            <span className="ml-1.5 rounded bg-indigo-500/15 px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-indigo-300">
              Studio
            </span>
          </div>
        </div>

        {/* Active Design System Switcher (Multi-DS: shadcn/ui, Banco Laranja DS, Custom N DS) */}
        <div className="relative">
          <button
            type="button"
            aria-expanded={dsMenuOpen}
            onClick={() => setDsMenuOpen((v) => !v)}
            className="flex min-h-8 items-center gap-2 rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-1 text-xs font-medium text-slate-100 hover:border-indigo-500/60"
            title="Trocar Design System alvo (shadcn/ui, Banco Laranja DS ou perfis customizados)"
          >
            <span
              className="h-2.5 w-2.5 shrink-0 rounded-full ring-1 ring-white/25"
              style={{
                backgroundColor: activeDesignSystem?.brandColor ?? "#6366F1",
              }}
              aria-hidden="true"
            />
            <span className="max-w-36 truncate">
              {activeDesignSystem?.name ?? "Design System"}
            </span>
            <ChevronDown className="h-3.5 w-3.5 text-slate-400" aria-hidden="true" />
          </button>

          {dsMenuOpen && (
            <>
              <div
                aria-hidden="true"
                onClick={() => setDsMenuOpen(false)}
                className="fixed inset-0 z-40"
              />
              <div className="absolute left-0 top-10 z-50 w-72 rounded-xl border border-[var(--ff-border)] bg-[#161925] p-1.5 shadow-2xl">
                <div className="px-2.5 py-1.5 text-[10px] font-semibold uppercase tracking-wider text-slate-400">
                  Design System Alvo ({designSystems.length})
                </div>

                <div className="space-y-0.5">
                  {designSystems.map((ds) => {
                    const isActive = ds.id === activeDesignSystem?.id;
                    return (
                      <button
                        key={ds.id}
                        type="button"
                        onClick={() => {
                          onSelectDesignSystem(ds.id);
                          setDsMenuOpen(false);
                        }}
                        className={`flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-xs transition-colors ${
                          isActive
                            ? "bg-indigo-600/20 text-white ring-1 ring-indigo-500/50"
                            : "text-slate-300 hover:bg-slate-800/70"
                        }`}
                      >
                        <div className="flex min-w-0 items-center gap-2">
                          <span
                            className="h-2.5 w-2.5 shrink-0 rounded-full ring-1 ring-white/25"
                            style={{ backgroundColor: ds.brandColor }}
                          />
                          <div className="min-w-0">
                            <div className="truncate font-semibold">{ds.name}</div>
                            <div className="truncate font-mono text-[10px] text-slate-400">
                              {ds.spec} · {ds.primitives} · {ds.codeConnect.entries.length} connect
                            </div>
                          </div>
                        </div>
                        {isActive && (
                          <Check className="h-3.5 w-3.5 shrink-0 text-emerald-400" aria-hidden="true" />
                        )}
                      </button>
                    );
                  })}
                </div>

                <div className="my-1.5 border-t border-[var(--ff-border)]" />

                <button
                  type="button"
                  onClick={() => {
                    setDsMenuOpen(false);
                    onOpenDesignSystemsManager();
                  }}
                  className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-indigo-300 hover:bg-indigo-500/15"
                >
                  <Plus className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Criar / Gerenciar Design Systems...</span>
                </button>
              </div>
            </>
          )}
        </div>

        <nav
          aria-label="Workspace views"
          className="flex items-center gap-1 rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] p-1"
        >
          {NAV_ITEMS.map((item) => {
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                aria-current={active ? "page" : undefined}
                onClick={() => onSelectTab(item.id)}
                className={`min-h-7 rounded-md px-2.5 py-1 text-xs font-medium transition-colors ${
                  active
                    ? "bg-indigo-600 text-white shadow-sm"
                    : "text-slate-400 hover:bg-slate-800/70 hover:text-slate-100"
                }`}
              >
                {item.label}
              </button>
            );
          })}
        </nav>
      </div>

      <div className="flex items-center gap-1.5">
        <div className="flex items-center gap-0.5 rounded-lg border border-[var(--ff-border)] bg-[#0d1019] p-0.5">
          <button
            type="button"
            onClick={onOpenScreenFig}
            className="flex min-h-7 items-center gap-1.5 rounded-md px-2 py-1 text-xs text-slate-300 hover:bg-slate-800 hover:text-white"
            title="Abrir arquivo .fig de tela"
          >
            <FolderOpen className="h-3.5 w-3.5 text-sky-400" aria-hidden="true" />
            <span className="hidden 2xl:inline">Abrir .fig</span>
          </button>
          <button
            type="button"
            onClick={onOpenDsFig}
            className="flex min-h-7 items-center gap-1.5 rounded-md px-2 py-1 text-xs text-slate-300 hover:bg-slate-800 hover:text-white"
            title="Carregar .fig de Design System para resolução cruzada offline"
          >
            <Library className="h-3.5 w-3.5 text-violet-400" aria-hidden="true" />
            <span className="hidden 2xl:inline">+ DS .fig</span>
          </button>
          <button
            type="button"
            onClick={onOpenClipboardModal}
            className="flex min-h-7 items-center gap-1.5 rounded-md px-2 py-1 text-xs text-slate-300 hover:bg-slate-800 hover:text-white"
            title="Colar payload Kiwi copiado direto do Figma (Cmd+V)"
          >
            <ClipboardPaste className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
            <span className="hidden 2xl:inline">Colar</span>
          </button>
        </div>

        <button
          type="button"
          onClick={onSelectRepo}
          className="flex min-h-8 items-center gap-1.5 rounded-lg border border-[var(--ff-border)] bg-[var(--ff-surface)] px-2.5 py-1 text-xs text-slate-200 hover:border-slate-600"
          title={targetRepoPath ?? "Selecionar repositório do Design System / Projeto alvo"}
        >
          <FolderGit2 className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
          <span className="max-w-28 truncate">{repoLabel}</span>
        </button>

        <button
          type="button"
          onClick={() => onSelectTab("agent")}
          className={`flex min-h-8 items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium transition-colors ${
            acpSession.connected
              ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-300"
              : "border-[var(--ff-border)] bg-[var(--ff-surface)] text-slate-300 hover:border-indigo-500/60"
          }`}
        >
          <Bot className="h-3.5 w-3.5" aria-hidden="true" />
          <span
            className={`h-1.5 w-1.5 rounded-full ${
              acpSession.connected ? "bg-emerald-400" : "bg-slate-500"
            }`}
            aria-hidden="true"
          />
          <span className="hidden lg:inline">
            {acpSession.connected
              ? acpSession.isMock
                ? "ACP Sim"
                : "Devin ACP"
              : "ACP"}
          </span>
        </button>

        <button
          type="button"
          onClick={onOpenSettings}
          aria-label="Configurações do Harness ACP e Workspace"
          className="flex h-8 w-8 items-center justify-center rounded-lg border border-[var(--ff-border)] bg-[var(--ff-surface)] text-slate-300 hover:border-slate-600 hover:text-white"
        >
          <Settings className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>
    </header>
  );
}

export function EmptyBadgeIcon() {
  return <Layers className="h-3.5 w-3.5" aria-hidden="true" />;
}
