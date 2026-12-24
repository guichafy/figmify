import { useEffect, useState, type ComponentProps, type ReactNode } from "react";
import { Files, Globe, Layers2, Link2 } from "lucide-react";
import { AgentPanel } from "./AgentPanel";
import { api } from "../lib/tauri";
import type { VisualIssue } from "../types";
import { AgentPreview } from "./AgentPreview";
import { CodeBrowser } from "./CodeBrowser";
import {
  DevServerOutputPanel,
  DevServerToolbar,
  DevServerTrustDialog,
} from "./DevServerControl";
import { FastRefresh } from "./FastRefresh";
import { RepositoryFiles, type RequestedRepositoryFile } from "./RepositoryFiles";
import { artifacts } from "./turn";
import { useDevServer } from "./useDevServer";
import { selectionSize, type VisualCapture } from "./visualReview";

const pages = [
  ["files", "Arquivos", Files],
  ["browser", "Navegador", Globe],
  ["preview", "Figma e prévias", Layers2],
  ["connect", "Code Connect", Link2],
] as const;
export type CodePage = (typeof pages)[number][0];

const review: Record<VisualIssue, string> = {
  layout: "Revise alinhamento, dimensões e espaçamentos do layout",
  typography: "Revise a família, o peso, o tamanho e as quebras de linha dos textos",
  color: "Confira as cores, opacidades e vínculos com os tokens do tema",
};

interface Props extends ComponentProps<typeof AgentPanel> {
  page: CodePage;
  onPage: (page: CodePage) => void;
  onPrepare: (request: string) => void;
  onCanvas: () => void;
  onOpenFig: () => void;
  requestedFile?: RequestedRepositoryFile | null;
  children: ReactNode;
}

export function CodeWorkspace({
  page,
  onPage,
  onPrepare,
  onCanvas,
  onOpenFig,
  requestedFile,
  children,
  ...chat
}: Props) {
  const { agent, workspace, docId, selection, visible, notify, busyElsewhere } = chat;
  const { turns, busy, session } = agent;
  const [attached, setAttached] = useState(true);
  const [shared, setShared] = useState(false);
  const [captured, setCaptured] = useState<(VisualCapture & { key: string }) | null>(null);
  const images = workspace.documents.find((d) => d.id === docId)?.images;
  const [filesVisited, setFilesVisited] = useState(false);
  const [configRevision, setConfigRevision] = useState(0);
  const lastTurn = turns.filter((turn) => turn.result || turn.error).at(-1)?.id ?? "";
  const key = JSON.stringify([docId, selection?.id]);
  const latest = turns.at(-1);
  const target =
    attached && docId && selection ? { docId, nodeId: selection.id, name: selection.name } : null;
  const profile = workspace.designSystems.find((ds) => ds.id === workspace.activeDesignSystemId);
  const locked = busy || busyElsewhere;
  const devServer = useDevServer(
    workspace.targetRepoPath,
    visible,
    lastTurn + "/" + configRevision,
    notify,
  );

  useEffect(() => {
    if (visible && page === "files") setFilesVisited(true);
  }, [visible, page]);

  // Only follow a finished implementation. Never pull the user away from a live
  // site, an open mapping form, or a different selection.
  useEffect(() => {
    if (latest?.result?.stopReason !== "end_turn" || page !== "files" || !visible) return;
    if (latest.target?.nodeId !== target?.nodeId || latest.target?.docId !== target?.docId) return;
    if (latest.result.screenshot || artifacts(latest.response).code.length) onPage("preview");
  }, [latest?.result]);

  function inspectSite() {
    onPage("browser");
    if (shared) {
      const live = session.connected ? session.mcpLive : workspace.acpConfig.attachMcpServer;
      const measure = live && attached && selectionSize(selection);
      onPrepare([
        "Inspecione a página aberta com o Chrome DevTools MCP. Compare o layout com a seleção do Figma, se anexada.",
        "Corrija apenas diferenças visuais estáveis e confirmadas. Ignore variações causadas por rolagem e animações.",
        "Se a medição for suspensa, interrompa os ajustes e informe o motivo. Preserve os componentes do Code Connect.",
        "Após cada ajuste, aguarde o Fast Refresh ou a atualização automática. Confirme a mudança na mesma aba pelo MCP, preservando a rolagem e as animações.",
        "Se não conseguir confirmar, suspenda as correções e peça autorização antes de recarregar.",
        ...(measure ? ["Use compare_preview_to_figma após confirmar cada atualização."] : []),
        "Verifique o console e a rede e informe o resultado antes e depois.",
      ].join(" "));
    }
  }

  async function report(issue: VisualIssue) {
    try {
      await api.reportVisualIssue(issue);
      onPrepare(
        `${review[issue]} em “${selection?.name}” conforme o Figma. Corrija a implementação e capture outra prévia. `,
      );
      notify("Revisão registrada nas skills. Confira o pedido antes de enviar.");
    } catch (error) {
      notify(String(error));
    }
  }

  return (
    <section
      aria-label="Code"
      className="min-w-0 flex-1 flex-col"
      style={{ display: visible ? "flex" : "none" }}
    >
      <nav
        aria-label="Ferramentas de Code"
        className="flex h-11 shrink-0 items-center gap-1 border-b border-line bg-panel px-3"
      >
        {pages.map(([id, name, Icon]) => (
          <button
            key={id}
            aria-current={page === id ? "page" : undefined}
            onClick={() => onPage(id)}
            className="flex shrink-0 items-center gap-2 rounded-md px-3 py-1.5 text-xs font-medium text-muted hover:bg-hover aria-[current=page]:bg-selected aria-[current=page]:text-accent"
          >
            <Icon size={15} />
            {name}
            {id === "browser" && shared && (
              <span className="size-1.5 rounded-full bg-success" title="Página compartilhada com Code" />
            )}
          </button>
        ))}
        <div className="ml-auto flex min-w-0 items-center gap-2">
          <DevServerToolbar
            controller={devServer}
            onOpenBrowser={() => onPage("browser")}
          />
          <button
            className="flex min-w-0 items-center gap-2 rounded-md px-3 py-1.5 text-xs text-muted hover:bg-hover"
            title="Revisar os vínculos do Design System"
            onClick={() => onPage("connect")}
          >
            <span className="size-2 shrink-0 rounded-full" style={{ background: profile?.brandColor }} />
            <span className="truncate">
              {profile?.name} · {workspace.codeConnect.entries.length} vínculos
            </span>
          </button>
        </div>
      </nav>
      {visible && workspace.targetRepoPath && (
        <>
          <FastRefresh
            repoPath={workspace.targetRepoPath}
            visible={page === "files" || page === "browser"}
            busy={locked}
            canRestartServer={
              devServer.snapshot.status === "running" ||
              devServer.snapshot.status === "starting" ||
              devServer.snapshot.status === "error"
            }
            restartingServer={devServer.pending || devServer.snapshot.status === "stopping"}
            onRestartServer={() => void devServer.restart()}
            onConfigured={() => setConfigRevision((n) => n + 1)}
          />
          <DevServerTrustDialog controller={devServer} repoPath={workspace.targetRepoPath} />
        </>
      )}
      {visible && page === "connect" && children}
      <div className={page === "connect" ? "hidden" : "flex min-h-0 flex-1"}>
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <div className="flex min-h-0 min-w-0 flex-1">
            {filesVisited && (
              <div className={page === "files" ? "flex min-w-0 flex-1" : "hidden"}>
                <RepositoryFiles
                  repoPath={workspace.targetRepoPath}
                  onSelectRepo={chat.onSelectRepo}
                  busy={locked}
                  revision={lastTurn + "/" + configRevision}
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
              devServer={devServer}
              node={selection}
              docId={docId}
              images={images}
              onShared={setShared}
              onInspect={inspectSite}
              onCompare={(capture) => {
                setCaptured({ key, ...capture });
                onPage("preview");
              }}
            />
            <div className={page === "preview" ? "agent-root min-w-0 flex-1" : "hidden"}>
              <AgentPreview
                key={key}
                node={selection}
                target={target}
                turns={turns}
                capture={captured?.key === key ? captured : null}
                busy={locked}
                images={images}
                onIssue={report}
                onOpenFig={onOpenFig}
                onCanvas={onCanvas}
                notify={notify}
              />
            </div>
          </div>
          <DevServerOutputPanel
            controller={devServer}
            onOpenBrowser={page === "browser" ? undefined : () => onPage("browser")}
          />
        </div>
        <aside
          className="studio-sidebar flex shrink-0 border-l border-line"
          aria-label="Assistente de implementação"
        >
          <AgentPanel
            {...chat}
            visible={visible && page !== "connect"}
            onAttach={setAttached}
            onBrowse={page === "browser" ? undefined : inspectSite}
            browserOpen={shared}
            onMappings={() => onPage("connect")}
          />
        </aside>
      </div>
    </section>
  );
}
