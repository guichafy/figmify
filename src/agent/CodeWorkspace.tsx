import { commands } from "../lib/commands";
import { useEffect, useState, type ReactNode } from "react";
import { Component, Files, Globe, Link2 } from "lucide-react";
import type { FigNode, VisualIssue, WorkspaceSnapshot } from "../types";
import type { InspectedElement } from "./browser";
import type { AgentController } from "./useAgent";
import { CodeBrowser } from "./CodeBrowser";
import { CodeExperiment } from "./CodeHistory";
import {
  DevServerOutputPanel,
  DevServerToolbar,
  DevServerTrustDialog,
} from "./DevServerControl";
import { FastRefresh } from "./FastRefresh";
import { MissingImports } from "./MissingImports";
import { RepositoryFiles, type RequestedRepositoryFile } from "./RepositoryFiles";
import type { DevServerController } from "./useDevServer";
import type { RunController } from "./useRunProject";

const pages = [
  ["files", commands.files.label, Files],
  ["browser", commands.browser.label, Globe],
  ["components", commands.components.label, Component],
  ["connect", commands.connect.label, Link2],
] as const;
export type CodePage = (typeof pages)[number][0];

interface CodeToolbarProps {
  workspace: WorkspaceSnapshot;
  devServer: DevServerController;
  visible: boolean;
  page: CodePage;
  shared: boolean;
  onPage: (page: CodePage) => void;
  onLinks: () => void;
}

export function CodeToolbar({
  workspace,
  devServer,
  visible,
  page,
  shared,
  onPage,
  onLinks,
}: CodeToolbarProps) {
  const profile = workspace.designSystems.find((ds) => ds.id === workspace.activeDesignSystemId);
  return (
    <nav
      aria-label="Ferramentas de Code"
      className="@container h-11 overflow-x-auto shrink-0 items-center gap-1 border-b border-line bg-panel px-3"
      style={{ display: visible ? "flex" : "none" }}
    >
      {pages.map(([id, name, Icon]) => (
        <button
          key={id}
          aria-current={page === id ? "page" : undefined}
          onClick={() => onPage(id)}
          className="flex shrink-0 items-center gap-1.5 rounded-md px-2 @min-[850px]:px-3 py-1.5 text-xs font-medium text-muted hover:bg-hover aria-[current=page]:bg-selected aria-[current=page]:text-accent"
        >
          <Icon size={15} />
          {name}
          {id === "browser" && shared && (
            <span className="size-1.5 rounded-full bg-success" title="Página compartilhada com Code" />
          )}
        </button>
      ))}
      <div className="ml-auto flex shrink-0 items-center gap-2">
        <DevServerToolbar
          controller={devServer}
          onOpenBrowser={() => onPage("browser")}
        />
        <button
          className="hidden @min-[970px]:flex max-w-60 min-w-0 items-center gap-2 rounded-md px-3 py-1.5 text-xs text-muted hover:bg-hover"
          title="Revisar os vínculos do Design System"
          onClick={onLinks}
        >
          <span className="size-2 shrink-0 rounded-full" style={{ background: profile?.brandColor }} />
          <span className="truncate">
            {profile?.name} · {workspace.codeConnect.entries.length} vínculos
          </span>
        </button>
      </div>
    </nav>
  );
}

interface Props {
  workspace: WorkspaceSnapshot;
  agent: AgentController;
  devServer: DevServerController;
  runner: RunController;
  docId: string | null;
  selection: FigNode | null;
  visible: boolean;
  busyElsewhere: boolean;
  page: CodePage;
  shared: boolean;
  onShared: (shared: boolean) => void;
  onPage: (page: CodePage) => void;
  onPrepare: (request: string) => void;
  onSelectRepo: () => void;
  onSwitchRepository: (snap: WorkspaceSnapshot, warning: string | null) => void;
  onCapture: (result: { workspace: WorkspaceSnapshot; docId: string; frameId: string; truncated: boolean }) => void;
  onInspectSite: (element?: InspectedElement | null) => void;
  inspectRequestNonce?: number;
  onReportIssue: (issue: VisualIssue) => void;
  colorRevision: number;
  requestedFile?: RequestedRepositoryFile | null;
  children: ReactNode;
}

export function CodeWorkspace({
  contentKey,
  ...props
}: Props & { contentKey: string }) {
  return (
    <section
      aria-label="Code"
      className="min-h-0 min-w-0 flex-1 flex-col"
      style={{ display: props.visible ? "flex" : "none" }}
    >
      <CodeContent key={contentKey} {...props} />
    </section>
  );
}

function CodeContent({
  workspace,
  agent,
  devServer,
  runner,
  docId,
  selection,
  visible,
  busyElsewhere,
  page,
  onShared,
  onPage,
  onPrepare,
  onSelectRepo,
  onCapture,
  onSwitchRepository,
  onInspectSite,
  inspectRequestNonce,
  onReportIssue,
  requestedFile,
  colorRevision,
  children,
}: Props) {
  const { turns, busy, session } = agent;
  const images = workspace.documents.find((d) => d.id === docId)?.images;
  const [filesVisited, setFilesVisited] = useState(false);
  const [configRevision, setConfigRevision] = useState(0);
  const lastTurn = turns.filter((turn) => turn.result || turn.error).at(-1)?.id ?? "";
  const profile = workspace.designSystems.find((ds) => ds.id === workspace.activeDesignSystemId);
  const locked = busy || busyElsewhere;

  useEffect(() => {
    const refresh = () => setConfigRevision((n) => n + 1);
    window.addEventListener("figmify:code-restored", refresh);
    return () => window.removeEventListener("figmify:code-restored", refresh);
  }, []);

  useEffect(() => {
    if (visible && page === "files") setFilesVisited(true);
  }, [visible, page]);

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      {visible && workspace.targetRepoPath && (
        <>
          <FastRefresh
            repoPath={workspace.targetRepoPath}
            visible={page === "files" || page === "browser"}
            busy={locked}
            canRestartServer={
              (devServer.snapshot.status === "running" && !devServer.snapshot.external) ||
              devServer.snapshot.status === "starting" ||
              devServer.snapshot.status === "error"
            }
            restartingServer={devServer.pending || devServer.snapshot.status === "stopping"}
            onRestartServer={() => void devServer.restart()}
            onConfigured={() => {
              setConfigRevision((n) => n + 1);
              void devServer.refresh();
            }}
          />
          <DevServerTrustDialog controller={devServer} repoPath={workspace.targetRepoPath} />
        </>
      )}
      {children}
      {workspace.targetRepoPath && (
        <CodeExperiment active={visible && (page === "files" || page === "browser")} busy={locked || devServer.pending} onSwitch={onSwitchRepository} />
      )}
      <div className={page !== "files" && page !== "browser" ? "hidden" : "flex min-h-0 flex-1 flex-col"}>
        <div className="flex min-h-0 min-w-0 flex-1">
          {filesVisited && (
            <div className={page === "files" ? "flex min-w-0 flex-1" : "hidden"}>
              <RepositoryFiles
                repoPath={workspace.targetRepoPath}
                onSelectRepo={onSelectRepo}
                busy={locked}
                revision={lastTurn + "/" + configRevision + "/" + colorRevision}
                requestedFile={requestedFile}
                onAsk={(path) =>
                  onPrepare(`Revise o arquivo ${JSON.stringify(path)} no repositório selecionado. `)
                }
              />
            </div>
          )}
          <CodeBrowser
            active={visible && page === "browser"}
            config={workspace.acpConfig}
            session={session}
            busy={locked}
            canvasBusy={busyElsewhere}
            devServer={devServer}
            runner={runner}
            node={selection}
            docId={docId}
            images={images}
            onShared={onShared}
            inspectRequestNonce={inspectRequestNonce}
            onSendDiagnostics={(request) => {
              const mock = session.connected ? session.isMock : workspace.acpConfig.useMockAgent;
              void agent.send(request, null, mock);
            }}
            onCapture={onCapture}
            onInspect={onInspectSite}
            onIssue={onReportIssue}
          />
        </div>
      </div>
      <DevServerOutputPanel
        controller={devServer}
        onOpenBrowser={page === "browser" ? undefined : () => onPage("browser")}
      >
        {profile && workspace.targetRepoPath && (
          <MissingImports profile={profile} revision={`${lastTurn}/${devServer.snapshot.status}`} />
        )}
      </DevServerOutputPanel>
    </div>
  );
}
