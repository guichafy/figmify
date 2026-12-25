import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import {
  ArrowLeft,
  ArrowRight,
  Globe,
  Layers2,
  Link2,
  LoaderCircle,
  Play,
  RefreshCw,
  ScanEye,
  Square,
  Terminal,
  X,
} from "lucide-react";
import { api } from "../lib/tauri";
import type { AcpHarnessConfig, AcpSessionInfo, FigNode, VisualIssue } from "../types";
import {
  formatPreparingLabel,
  isPreparing,
  shouldAutoFillAddress,
} from "./devServer";
import type { DevServerController } from "./useDevServer";
import { phaseLabel } from "./runProject";
import type { RunController } from "./useRunProject";
import { localPreviewUrl } from "./turn";
import { canShareCodeBrowser } from "./providers";
import { BrowserComparison, makeReference, selectionSize, type VisualCapture } from "./visualReview";
import { pagePoint, queueAction, sameOrigin, type BrowserAction, type OpenBrowser } from "./browser";

const FRAME_RETRY_DELAYS = [500, 1000, 2000];

interface Props {
  active: boolean;
  config: AcpHarnessConfig;
  session: AcpSessionInfo;
  node: FigNode | null;
  docId: string | null;
  images?: Record<string, string>;
  busy: boolean;
  canvasBusy?: boolean;
  devServer: DevServerController;
  runner: RunController;
  onShared: (shared: boolean) => void;
  onInspect: () => void;
  onIssue: (issue: VisualIssue) => void;
}

export function CodeBrowser({
  active,
  config,
  session,
  node,
  docId,
  images,
  busy,
  canvasBusy = false,
  devServer,
  runner,
  onShared,
  onInspect,
  onIssue,
}: Props) {
  const [address, setAddress] = useState("");
  const [browser, setBrowser] = useState<OpenBrowser | null>(null);
  const [viewport, setViewport] = useState("frame");
  const [share, setShare] = useState(true);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const [frameFailure, setFrameFailure] = useState<{ count: number; message: string } | null>(null);
  const [retrying, setRetrying] = useState(false);
  const [comparisonWarning, setComparisonWarning] = useState("");
  const [comparisonCapture, setComparisonCapture] = useState<VisualCapture | null>(null);
  const queue = useRef<BrowserAction[]>([]);
  const running = useRef(false);
  const current = useRef("");
  const field = useRef<HTMLInputElement>(null);
  const card = useRef<HTMLDivElement>(null);
  const lastAutoUrl = useRef<string | null>(null);
  const takenRequest = useRef<number | null>(null);
  const frame = browser?.frame;
  const comparing = Boolean(browser && frame && node && comparisonCapture);
  const frameDelay = frameFailure ? FRAME_RETRY_DELAYS.at(frameFailure.count - 1) : 220;
  const framePaused = frameDelay === undefined;
  const localAgent = canShareCodeBrowser(config);
  const openBlocked = !browser && busy && session.devtoolsAttached;
  const forceIsolated = !browser && busy && share && localAgent && !session.devtoolsAttached;
  const effectiveShare = share && localAgent && !busy;
  // Opening replaces the Chrome that this session uses, so it ends even without sharing.
  const attachedElsewhere = !browser && session.devtoolsAttached;
  const closeBlocked = Boolean(browser?.devtools && busy);
  const { openRequest } = runner;
  const { status, url: serverUrl } = devServer.snapshot;
  // Only once the project was read, and not when reading it failed.
  const withoutApp = devServer.discovered && status === "stopped"
    && !devServer.snapshot.plan && !devServer.snapshot.error;
  const runLabel = phaseLabel(runner.phase, runner.suggestInstall);
  // A request that has not reached the server yet. While it asks, its dialog covers this.
  const requested = runner.checking || runner.phase === "waiting-agent";
  const compareBlocked = Boolean(browser?.devtools ? busy : canvasBusy);
  const resizeBlocked = Boolean(browser?.devtools && busy);
  const selection = selectionSize(node);
  const matches = frame && selection && frame.width === selection[0] && frame.height === selection[1];
  const sizes = [
    { id: "auto", name: "Desktop", pixels: [1440, 900] },
    { id: "tablet", name: "Tablet", pixels: [768, 1024] },
    { id: "mobile", name: "Celular", pixels: [390, 844] },
    ...(selection ? [{ id: "frame", name: "Seleção", pixels: selection }] : []),
  ];

  const selectedSize = sizes.find((size) => size.id === viewport);
  const customSize =
    frame &&
    (!selectedSize || frame.width !== selectedSize.pixels[0] || frame.height !== selectedSize.pixels[1]);

  async function send(action: BrowserAction) {
    const id = current.current;
    if (!id || (action.kind === "frame" && running.current)) return;
    queueAction(queue.current, action);
    if (running.current) return;
    running.current = true;
    try {
      while (id === current.current && queue.current.length) {
        const next = queue.current.shift()!;
        try {
          const result = await api.codeBrowserAction(id, next);
          if (current.current !== id) break;
          if (next.kind === "capture") setComparisonCapture({ image: result.image });
          else {
            setBrowser((prev) => prev && { ...prev, frame: result });
            setFrameFailure(null);
          }
          if (next.kind !== "frame") setError("");
        } catch (err) {
          if (current.current !== id) break;
          if (next.kind === "frame") {
            // A missed read must not discard input queued while Chrome was busy.
            const message = err instanceof Error ? err.message : String(err).replace(/^Invalid input: /, "");
            setFrameFailure((prev) => ({ count: (prev?.count ?? 0) + 1, message }));
          } else {
            setError(String(err));
            queue.current = [];
          }
        }
      }
    } finally {
      running.current = false;
    }
  }

  async function retryFrame() {
    if (running.current) return;
    setRetrying(true);
    try {
      await send({ kind: "frame" });
    } finally {
      setRetrying(false);
    }
  }

  useEffect(() => {
    if (active && !browser) field.current?.focus();
  }, [active, browser?.id]);

  useEffect(() => {
    if (frame?.url) setAddress(frame.url);
  }, [frame?.url]);

  useEffect(() => {
    const nextUrl = status === "running" ? serverUrl : null;
    if (!nextUrl) return;
    setAddress((prev) => {
      if (!shouldAutoFillAddress(prev, Boolean(browser), lastAutoUrl.current)) return prev;
      lastAutoUrl.current = nextUrl;
      return nextUrl;
    });
  }, [status, serverUrl, browser]);

  useEffect(() => {
    setComparisonWarning("");
  }, [frame?.url, frame?.width, frame?.height, docId, node?.id]);

  useEffect(() => {
    setComparisonCapture(null);
  }, [docId, node?.id, browser?.id]);

  useEffect(() => {
    // After the last retry, wait for an explicit request without navigating the tab.
    if (!active || !browser || comparing || frameDelay === undefined || pending) return;
    const timer = setInterval(() => {
      if (!document.hidden && !document.querySelector("dialog[open]")) void send({ kind: "frame" });
    }, frameDelay);
    return () => clearInterval(timer);
  }, [active, browser?.id, comparing, frameDelay, pending]);

  function exitComparison() {
    setComparisonCapture(null);
    setComparisonWarning("");
  }

  // "Rodar projeto" asks once. This component mounts again with another profile or agent, so the
  // request is given back before anything else.
  useEffect(() => {
    if (!openRequest || pending || takenRequest.current === openRequest.id) return;
    takenRequest.current = openRequest.id;
    runner.opened(openRequest.id);
    const { url, isolated, started } = openRequest;
    if (attachedElsewhere) {
      setError("");
      setAddress(url);
    } else if (!frame || !sameOrigin(frame.url, url)) {
      void open(url, isolated || session.connected);
    } else if (started) {
      // The page was left without its server, and may be an error page that never tries again.
      exitComparison();
      void send({ kind: "reload" });
    }
  }, [openRequest, pending]);

  async function open(explicitUrl?: string, isolated = false) {
    const raw = explicitUrl ?? address;
    const url = localPreviewUrl(raw, location.origin);
    if (!url) {
      setError("Informe uma URL local com a porta do servidor, como http://localhost:5173.");
      return;
    }
    if (explicitUrl) setAddress(url);
    setError("");
    if (browser) {
      exitComparison();
      await send({ kind: "navigate", url });
      return;
    }
    setPending(true);
    try {
      const [width, height] = (sizes.find((s) => s.id === viewport) ?? sizes[0]).pixels;
      const opened = await api.openCodeBrowser(url, width, height, effectiveShare && !isolated);
      current.current = opened.id;
      setBrowser(opened);
      onShared(opened.devtools);
    } catch (err) {
      setError(String(err));
    } finally {
      setPending(false);
    }
  }

  async function shareOpenBrowser() {
    if (!browser || browser.devtools || !localAgent || busy || pending) return;
    setError("");
    setPending(true);
    try {
      const upgraded = await api.shareCodeBrowser(browser.id);
      if (current.current === upgraded.id) {
        setBrowser(upgraded);
        onShared(upgraded.devtools);
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setPending(false);
    }
  }

  async function compare() {
    if (!browser || !node || !docId) return;
    setComparisonWarning("");
    if (!matches) return send({ kind: "capture" });
    setPending(true);
    try {
      const capture = await api.compareCodeBrowser(browser.id, makeReference(docId, node, images));
      if (current.current === browser.id) setComparisonCapture(capture);
    } catch (err) {
      if (current.current === browser.id) setComparisonWarning(String(err));
    } finally {
      setPending(false);
    }
  }

  async function close() {
    if (!browser) return;
    setPending(true);
    try {
      await api.closeCodeBrowser(browser.id);
      current.current = "";
      queue.current = [];
      setBrowser(null);
      setComparisonCapture(null);
      setFrameFailure(null);
      onShared(false);
      setError("");
    } catch (err) {
      setError(String(err));
    } finally {
      setPending(false);
    }
  }

  function nextStep() {
    if (withoutApp) {
      return "Esta pasta não tem um app web que o Figmify consiga iniciar. Crie um projeto novo ou abra a pasta de um app web.";
    }
    if (!devServer.selectedTarget) {
      return "Inicie o servidor de desenvolvimento e cole o endereço local na barra acima. O Chrome usa um perfil temporário.";
    }
    if (status === "running") {
      return serverUrl
        ? "O app está rodando. Abra-o abaixo ou cole outro endereço local na barra acima."
        : "O servidor está em execução, mas o endereço dele não pode ser aberto aqui. Veja o motivo na saída.";
    }
    if (requested || isPreparing(status)) return "Quando o app estiver rodando, você pode abri-lo aqui.";
    if (status === "stopping") return "O servidor está encerrando. Aguarde para rodar o projeto de novo.";
    if (status === "available") {
      return "O Vite deste projeto já está em execução. Escolha como usá-lo para abrir o app.";
    }
    return <>Clique em <strong>{runLabel}</strong> para {runner.phase !== "failed" && "instalar o que falta e "}abrir o app aqui.</>;
  }

  function pointer(
    e: PointerEvent<HTMLImageElement>,
    event: "mousePressed" | "mouseReleased" | "mouseMoved",
  ) {
    if (!frame || e.button > 0) return;
    if (event === "mousePressed") {
      e.currentTarget.focus();
      e.currentTarget.setPointerCapture(e.pointerId);
    }
    const point = pagePoint(e.currentTarget.getBoundingClientRect(), frame, e.clientX, e.clientY);
    void send({
      kind: "mouse",
      event,
      ...point,
      buttons: e.buttons,
      clickCount: event === "mouseMoved" ? 0 : 1,
    });
  }

  function keyboard(e: KeyboardEvent<HTMLImageElement>) {
    // Escape returns to the address bar. Keep native paste and backwards focus traversal.
    if (e.key === "Escape") {
      field.current?.focus();
      return;
    }
    if (e.key === "Tab" && e.shiftKey) return;
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "v") return;
    e.preventDefault();
    e.stopPropagation();
    const down = e.type === "keydown";
    const modifiers =
      Number(e.altKey) + 2 * Number(e.ctrlKey) + 4 * Number(e.metaKey) + 8 * Number(e.shiftKey);
    const text = e.key === "Enter" ? "\r" : e.key.length === 1 ? e.key : "";
    void send({
      kind: "key",
      event: down ? "keyDown" : "keyUp",
      key: e.key,
      code: e.code,
      keyCode: e.keyCode,
      modifiers,
      text: down && !e.metaKey && !e.ctrlKey ? text : "",
    });
  }

  return (
    <section className={active ? "agent-root agent-stage" : "hidden"} aria-label="Navegador local">
      <form
        className="agent-bar"
        onSubmit={(event) => {
          event.preventDefault();
          void open();
        }}
      >
        <button
          disabled={!frame?.canBack}
          title="Voltar"
          type="button"
          onClick={() => {
            exitComparison();
            void send({ kind: "back" });
          }}
        >
          <ArrowLeft />
        </button>
        <button
          disabled={!frame?.canForward}
          title="Avançar"
          type="button"
          onClick={() => {
            exitComparison();
            void send({ kind: "forward" });
          }}
        >
          <ArrowRight />
        </button>
        <button
          disabled={!browser}
          title="Recarregar"
          type="button"
          onClick={() => {
            exitComparison();
            void send({ kind: "reload" });
          }}
        >
          <RefreshCw />
        </button>
        <label className="flex min-w-0 flex-1 items-center gap-2 rounded-md bg-surface px-3 focus-within:ring-1 focus-within:ring-accent">
          <Globe size={14} className="shrink-0" />
          <input
            type="url"
            required
            aria-label="URL do servidor local"
            placeholder="http://localhost:5173"
            className="min-w-0 flex-1 py-2 text-body outline-none"
            spellCheck={false}
            ref={field}
            value={address}
            onChange={(e) => setAddress(e.target.value)}
          />
        </label>
        <button
          className="primary"
          type="submit"
          disabled={pending || openBlocked}
          title={
            forceIsolated
              ? "Abrir em modo isolado sem interromper o agente em execução"
              : openBlocked
                ? "Aguarde o agente concluir para abrir o navegador"
                : undefined
          }
        >
          {pending ? <LoaderCircle className="animate-spin" /> : "Abrir"}
        </button>
        <select
          aria-label="Tamanho da página"
          disabled={pending || resizeBlocked}
          value={customSize ? "current" : (selectedSize?.id ?? "auto")}
          onChange={(e) => {
            const size = sizes.find((s) => s.id === e.target.value)!;
            exitComparison();
            setViewport(size.id);
            if (browser) void send({ kind: "resize", width: size.pixels[0], height: size.pixels[1] });
          }}
        >
          {customSize && (
            <option disabled value="current">
              Atual · {frame.width} × {frame.height}
            </option>
          )}
          {sizes.map(({ id, name, pixels }) => (
            <option key={id} value={id}>
              {name} · {pixels.join(" × ")}
            </option>
          ))}
        </select>
        {browser && (
          <button
            type="button"
            disabled={pending || closeBlocked}
            onClick={close}
            title={
              closeBlocked
                ? "Aguarde o agente concluir para fechar a aba compartilhada"
                : browser.devtools
                  ? "Fechar Chrome e desconectar a sessão de Code"
                  : "Fechar Chrome"
            }
            aria-label="Fechar preview local"
          >
            <X />
          </button>
        )}
      </form>
      {(error || comparisonWarning) && (
        <p role="alert" className={`border-b border-line bg-panel px-5 py-3 text-xs ${error ? "text-danger" : "text-warning"}`}>
          {error || comparisonWarning}
        </p>
      )}
      {browser && frame ? (
        comparing && node && comparisonCapture ? (
          <BrowserComparison
            active={active}
            capture={comparisonCapture}
            node={node}
            images={images}
            busy={busy}
            compareDisabled={compareBlocked}
            resizeDisabled={resizeBlocked}
            pending={pending}
            canInspect={browser.devtools}
            matches={Boolean(matches)}
            selection={selection}
            onRefresh={() => void compare()}
            onExit={exitComparison}
            onResize={() => {
              if (!selection) return;
              exitComparison();
              setViewport("frame");
              void send({ kind: "resize", width: selection[0], height: selection[1] });
            }}
            onIssue={onIssue}
            onInspect={onInspect}
          />
        ) : (
          <>
            {frameFailure && (
              <div className="agent-bar" role={framePaused ? "alert" : "status"}>
                {framePaused ? (
                  <>
                    <span className="min-w-0 wrap-anywhere text-warning">
                      Prévia pausada após {FRAME_RETRY_DELAYS.length} tentativas. {frameFailure.message}
                    </span>
                    <button className="primary ml-auto shrink-0" disabled={pending || retrying} onClick={retryFrame}>
                      {retrying ? <LoaderCircle className="animate-spin" /> : <RefreshCw />}
                      Tentar novamente
                    </button>
                  </>
                ) : (
                  <>
                    <LoaderCircle className="animate-spin" />
                    Recuperando a prévia · tentativa {frameFailure.count} de {FRAME_RETRY_DELAYS.length}
                  </>
                )}
              </div>
            )}
            <div className="flex min-h-0 flex-1 items-center justify-center overflow-hidden bg-canvas">
              <img
                tabIndex={0}
                className="max-h-full max-w-full select-none focus-visible:outline-offset-[-2px]"
                draggable={false}
                src={frame.image}
                alt="Página interativa do Chrome. Escape volta ao endereço."
                onPointerDown={(e) => pointer(e, "mousePressed")}
                onPointerUp={(e) => pointer(e, "mouseReleased")}
                onPointerMove={(e) => pointer(e, "mouseMoved")}
                onWheel={(e) => {
                  const point = pagePoint(
                    e.currentTarget.getBoundingClientRect(),
                    frame,
                    e.clientX,
                    e.clientY,
                  );
                  void send({
                    kind: "mouse",
                    event: "mouseWheel",
                    ...point,
                    deltaX: e.deltaX,
                    deltaY: e.deltaY,
                  });
                }}
                onKeyDown={keyboard}
                onKeyUp={keyboard}
                onPaste={(e) => {
                  e.preventDefault();
                  void send({ kind: "insert", text: e.clipboardData.getData("text/plain") });
                }}
              />
            </div>
            {node && !matches && (
              <div className="agent-bar border-t border-line">
                {selection ? (
                  <>
                    A medição 1:1 requer o tamanho da seleção.
                    <button disabled={pending || resizeBlocked} className="ml-auto" onClick={() => {
                      setViewport("frame");
                      void send({ kind: "resize", width: selection[0], height: selection[1] });
                    }}>Usar {selection.join(" × ")}</button>
                  </>
                ) : "Para medir em 1:1, selecione uma camada visível de até 3840 × 2160 px."}
              </div>
            )}
            <div className="agent-bar border-t border-line">
              <span className="min-w-0 truncate">
                {frame.width} × {frame.height} ·{" "}
                {browser.devtools
                  ? session.devtoolsAttached
                    ? "DevTools MCP enviado à sessão"
                    : "DevTools MCP configurado"
                  : "Chrome isolado"}
              </span>
              {!browser.devtools && localAgent && (
                <button
                  type="button"
                  className="shrink-0"
                  disabled={pending || busy}
                  onClick={() => void shareOpenBrowser()}
                  title={
                    busy
                      ? "Aguarde o agente concluir para conectar o Chrome DevTools MCP"
                      : "Conectar o Chrome DevTools MCP a esta aba (encerra a sessão atual de Code)"
                  }
                >
                  <Link2 />
                  Compartilhar com Code
                </button>
              )}
              <button
                disabled={!node || pending || compareBlocked}
                className="ml-auto shrink-0"
                title={
                  compareBlocked
                    ? "Aguarde o agente concluir para comparar com o Figma"
                    : undefined
                }
                onClick={compare}
              >
                {pending ? <LoaderCircle className="animate-spin" /> : <Layers2 />}
                Comparar com Figma
              </button>
              {browser.devtools && (
                <button className="primary shrink-0" disabled={busy || pending || (!!node && !matches)} onClick={onInspect}>
                  <ScanEye />
                  Inspecionar e corrigir
                </button>
              )}
            </div>
          </>
        )
      ) : (
        <div className="figmify-canvas-grid figmify-scroll flex min-h-0 flex-1 overflow-y-auto">
          <div className="m-auto max-w-[390px] px-6 py-4 text-body">
            <Globe className="mb-4 text-accent" size={34} strokeWidth={1.5} />
            <h2 className="text-ink">{withoutApp ? "Nenhum app para abrir" : "Abra o site do projeto"}</h2>
            <p className="mt-2">{nextStep()}</p>
            {devServer.selectedTarget && (
              // Each state has its own `key` and leaves the focus on the card. Otherwise React would
              // turn the button just pressed into the one that undoes it, and a second Enter would act.
              <div ref={card} tabIndex={-1} className="mt-4 rounded-xl border border-line bg-panel p-3.5 text-xs">
                {status === "running" && serverUrl ? (
                  <div key="running" className="space-y-2.5">
                    <div className="flex items-center gap-2 font-medium text-ink">
                      <span className="size-2 shrink-0 rounded-full bg-success" aria-hidden="true" />
                      <span className="truncate">
                        {devServer.selectedTarget.frameworkLabel} {devServer.snapshot.external ? "externo conectado em" : "pronto em"}{" "}
                        <code className="font-mono">{serverUrl}</code>
                      </span>
                    </div>
                    {attachedElsewhere && (
                      <p id="attached-elsewhere" className="text-warning">
                        O agente está conectado a outra aba. Abrir aqui encerra essa sessão.
                      </p>
                    )}
                    <div className="flex flex-wrap items-center gap-2">
                      <button
                        type="button"
                        className="primary"
                        disabled={pending || openBlocked}
                        aria-describedby={attachedElsewhere ? "attached-elsewhere" : undefined}
                        onClick={() => void open(serverUrl)}
                      >
                        <Globe size={14} aria-hidden="true" />
                        {forceIsolated ? "Abrir em modo isolado" : "Abrir no Navegador"}
                      </button>
                      <button
                        type="button"
                        onClick={() => devServer.setLogsOpen(true)}
                      >
                        <Terminal size={14} aria-hidden="true" />
                        Ver saída
                      </button>
                    </div>
                  </div>
                ) : status === "running" ? (
                  <button key="output" type="button" className="primary" onClick={() => devServer.setLogsOpen(true)}>
                    <Terminal size={14} aria-hidden="true" />
                    Ver saída
                  </button>
                ) : isPreparing(status) ? (
                  <div key="preparing" className="flex flex-wrap items-center gap-2">
                    <span className="flex items-center gap-2 font-medium text-ink">
                      <LoaderCircle size={14} className="animate-spin text-accent" aria-hidden="true" />
                      {formatPreparingLabel(status, devServer.selectedTarget)}
                    </span>
                    <button
                      type="button"
                      className="ml-auto"
                      onClick={() => devServer.setLogsOpen(true)}
                    >
                      <Terminal size={14} aria-hidden="true" />
                      Ver saída
                    </button>
                    <button
                      type="button"
                      disabled={devServer.pending}
                      onClick={() => {
                        card.current?.focus();
                        void devServer.stop();
                      }}
                    >
                      <Square size={12} fill="currentColor" aria-hidden="true" />
                      {status === "installing" ? "Cancelar instalação" : "Parar"}
                    </button>
                  </div>
                ) : requested ? (
                  <div key="requested" className="flex flex-wrap items-center gap-2">
                    <span className="flex items-center gap-2 font-medium text-ink">
                      <LoaderCircle size={14} className="animate-spin text-accent" aria-hidden="true" />
                      {runner.phase === "waiting-agent" ? runLabel : "Verificando o projeto…"}
                    </span>
                    <button
                      type="button"
                      className="ml-auto"
                      onClick={() => {
                        card.current?.focus();
                        runner.cancel();
                      }}
                    >
                      Cancelar
                    </button>
                  </div>
                ) : (
                  <div key="idle" className="flex flex-wrap items-center gap-2">
                    {runner.error && <p className="w-full wrap-anywhere text-danger">{runner.error}</p>}
                    <button
                      type="button"
                      className="primary"
                      disabled={status === "available" ? devServer.pending : runner.blocked || runner.active}
                      onClick={() => {
                        if (status === "available") devServer.requestStart();
                        else {
                          card.current?.focus();
                          runner.run({ forceInstall: runner.suggestInstall });
                        }
                      }}
                    >
                      <Play size={13} fill="currentColor" aria-hidden="true" />
                      {status === "available" ? "Escolher como usar o Vite" : runLabel}
                    </button>
                    {devServer.snapshot.error && (
                      <button
                        type="button"
                        className="ml-auto"
                        onClick={() => devServer.setLogsOpen(true)}
                      >
                        <Terminal size={14} aria-hidden="true" />
                        Ver saída
                      </button>
                    )}
                  </div>
                )}
              </div>
            )}
            {localAgent ? (
              <>
                <label className="mt-5 flex items-center gap-2 font-medium text-ink">
                  <input
                    type="checkbox"
                    checked={share}
                    disabled={pending || busy}
                    onChange={(e) => setShare(e.target.checked)}
                  />
                  Compartilhar com o agente de Code
                </label>
                {openBlocked ? (
                  <p className="mt-2 text-xs leading-relaxed text-warning" role="status">
                    Aguarde o agente concluir para abrir um novo navegador enquanto a sessão usa o
                    Chrome DevTools MCP.
                  </p>
                ) : forceIsolated ? (
                  <p className="mt-2 text-xs leading-relaxed text-body" role="status">
                    Agente em execução: o navegador abrirá em <strong>modo isolado</strong> para não
                    interromper o pedido atual. Quando o agente terminar, você poderá clicar em{" "}
                    <strong>Compartilhar com Code</strong> sem recarregar a página.
                  </p>
                ) : share && (
                  <p className="mt-2 text-xs leading-relaxed text-muted">
                    O Chrome DevTools MCP pode ler e controlar esta página, inclusive console e rede.
                    Evite dados sensíveis. O Figmify confere os arquivos do projeto antes de salvar a
                    prévia em <code>.figmify</code>. Só rolar a página ou reproduzir animações não gera uma versão.
                    Com a seleção anexada em 1×, o agente recebe as diferenças visuais por camada.
                    {session.connected && (
                      <strong className="mt-2 block text-warning">
                        Ao abrir, Code encerra a sessão atual. O chat fica visível, mas o agente se
                        reconecta sem o contexto anterior no próximo pedido.
                      </strong>
                    )}
                  </p>
                )}
              </>
            ) : (
              <p className="mt-4 text-xs text-muted">
                Para usar o Chrome DevTools MCP, conecte um agente local fora do simulador.
              </p>
            )}
          </div>
        </div>
      )}
    </section>
  );
}
