import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import {
  ChevronDown,
  CircleAlert,
  ExternalLink,
  LoaderCircle,
  Play,
  ShieldAlert,
  X,
} from "lucide-react";
import { CommandList } from "../agent/CommandList";
import type { ToolStatus } from "../agent/devServer";
import {
  installSummary, missingTools, nodeNote, phaseAnnouncement, phaseLabel, runCommands,
} from "../agent/runProject";
import type { DevServerController } from "../agent/useDevServer";
import type { RunController, RunQuestion } from "../agent/useRunProject";
import { api } from "../lib/tauri";

interface Props {
  controller: RunController;
  devServer: DevServerController;
  notify: (message: string) => void;
}

const menuItem = "flex w-full items-center rounded-lg px-2.5 py-2 text-left text-xs font-medium text-body hover:bg-hover hover:text-ink aria-disabled:cursor-default aria-disabled:opacity-60";

/** "Rodar projeto" in the top bar: one button for every phase, its menu and its questions. */
export function RunProject({ controller, devServer, notify }: Props) {
  const { phase, error, active, checking, failures, question } = controller;
  const [open, setOpen] = useState(false);
  const main = useRef<HTMLButtonElement>(null);
  const more = useRef<HTMLButtonElement>(null);
  const panel = useId();
  const { external, status } = devServer.snapshot;
  const failed = phase === "failed" && !active;
  const preparing = phase === "waiting-agent" || phase === "installing" || phase === "starting";
  const busy = preparing || checking;
  // Another action on the server has no answer yet. A request can wait for the install of a new
  // project, which nobody asked for.
  const blocked = !active && ((devServer.pending && !devServer.pendingInstall()) || status === "stopping");

  // A failure explains itself where the person is, without taking the focus from the Canvas.
  const seenFailures = useRef(failures);
  useEffect(() => {
    if (failures > seenFailures.current) setOpen(true);
    seenFailures.current = failures;
  }, [failures]);
  useEffect(() => {
    if (!failed) setOpen(false);
  }, [phase, failed]);

  if (phase === "hidden") return null;

  const retry = () => controller.run({ forceInstall: controller.suggestInstall });
  const label = failed && controller.suggestInstall ? "Instalar e tentar novamente" : phaseLabel(phase);
  // `server` actions would be dropped while another one has no answer.
  const actions: { name: string; act: () => void; server?: boolean }[] = failed
    ? [{ name: "Ver detalhes", act: controller.showDetails }]
    : phase === "running" && !active
      ? [
          ...(external ? [] : [{ name: "Reiniciar", act: controller.restart, server: true }]),
          { name: external ? "Desconectar do Vite" : "Parar", act: controller.stop, server: true },
          { name: "Ver detalhes", act: controller.showDetails },
        ]
      : active || preparing
        ? [
            { name: "Cancelar", act: controller.cancel, server: true },
            ...(phase === "installing" || phase === "starting"
              ? [{ name: "Ver detalhes", act: controller.showDetails }] : []),
          ]
        : [];

  // The buttons of the menu go away with it.
  function choose(act: () => void) {
    setOpen(false);
    main.current?.focus();
    act();
  }

  function press() {
    if (blocked) return;
    if (phase === "running") controller.view();
    else if (failed) retry();
    // Following something that is already preparing is a request too.
    else if (preparing && active) setOpen((value) => !value);
    else controller.run();
  }

  const tone = failed
    ? "border border-danger/50 bg-danger/10 text-danger hover:bg-danger/20"
    : phase === "running" || busy
      ? "border border-line bg-surface text-ink hover:bg-hover"
      : "border border-transparent bg-action text-white hover:bg-action-hover";

  return (
    <div
      className="relative flex shrink-0 items-center"
      onBlur={(event) => {
        if (!failed && event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) setOpen(false);
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape" && open) {
          event.stopPropagation();
          setOpen(false);
          (more.current ?? main.current)?.focus();
        }
      }}
    >
      <button
        ref={main}
        type="button"
        aria-disabled={blocked || (checking && !preparing) || undefined}
        aria-busy={busy || undefined}
        aria-expanded={preparing && active ? open : undefined}
        title={failed ? error : preparing && !active ? "Abrir o app quando estiver pronto" : undefined}
        onClick={(event) => {
          // WebKit does not focus buttons on pointer clicks.
          event.currentTarget.focus();
          // The second half of a double click lands on whatever the first one led to.
          if (event.detail < 2) press();
        }}
        className={`flex h-8 items-center gap-1.5 px-2.5 text-xs font-medium whitespace-nowrap aria-disabled:cursor-default aria-disabled:opacity-60 ${
          actions.length ? "rounded-l-lg" : "rounded-lg"
        } ${tone}`}
      >
        {busy ? <LoaderCircle size={14} className="shrink-0 motion-safe:animate-spin" aria-hidden="true" />
          : failed ? <CircleAlert size={14} className="shrink-0" aria-hidden="true" />
          : phase === "running" ? <span className="size-2 shrink-0 rounded-full bg-success" aria-hidden="true" />
          : <Play size={12} fill="currentColor" className="shrink-0" aria-hidden="true" />}
        {label}
      </button>
      {actions.length > 0 && (
        <button
          ref={more}
          type="button"
          aria-label="Mais opções do projeto"
          title="Mais opções do projeto"
          aria-expanded={open}
          aria-controls={open ? panel : undefined}
          onClick={(event) => {
            event.currentTarget.focus();
            setOpen((value) => !value);
          }}
          className={`-ml-px flex h-8 items-center rounded-r-lg px-1.5 ${tone}`}
        >
          <ChevronDown size={14} aria-hidden="true" />
        </button>
      )}

      {/* Only after a request, so that a server started in Code is not announced here. */}
      {controller.used && (
        <span role="status" className="visually-hidden">
          {checking && !preparing ? "Verificando o projeto…" : phaseAnnouncement(phase, error)}
        </span>
      )}

      {open && failed && (
        <div
          id={panel}
          role="group"
          aria-label="Falha ao rodar o projeto"
          className="absolute top-10 right-0 z-50 w-80 rounded-xl border border-line bg-panel p-3.5 text-xs shadow-popover"
        >
          <div className="flex items-start gap-2">
            <CircleAlert size={15} className="mt-px shrink-0 text-danger" aria-hidden="true" />
            <div className="figmify-scroll max-h-48 min-w-0 flex-1 space-y-1.5 overflow-y-auto leading-relaxed text-body">
              <p className="font-semibold text-ink">
                {controller.onlyInstalled ? "Não foi possível instalar as dependências" : "Não foi possível rodar o projeto"}
              </p>
              <p className="wrap-anywhere">{error}</p>
              {status === "error" && <NodeNote controller={controller} devServer={devServer} />}
            </div>
            <button
              type="button"
              aria-label="Fechar aviso"
              onClick={() => choose(() => {})}
              className="-mt-1 -mr-1 shrink-0 rounded-md p-1.5 text-muted hover:bg-hover hover:text-ink"
            >
              <X size={14} aria-hidden="true" />
            </button>
          </div>
          <div className="mt-3 flex flex-wrap justify-end gap-2 font-medium">
            <button type="button" className="rounded-lg px-3 py-2 text-body hover:bg-hover"
              onClick={() => choose(controller.showDetails)}>
              Ver detalhes
            </button>
            <button type="button" className="rounded-lg bg-action px-3 py-2 text-white hover:bg-action-hover"
              onClick={() => choose(retry)}>
              {label}
            </button>
          </div>
        </div>
      )}
      {open && !failed && actions.length > 0 && (
        <>
          <div aria-hidden="true" onClick={() => setOpen(false)} className="fixed inset-0 z-40" />
          <div
            id={panel}
            role="group"
            aria-label="Opções do projeto"
            className="absolute top-10 right-0 z-50 w-48 rounded-xl border border-line bg-panel p-1.5 shadow-popover"
          >
            {actions.map(({ name, act, server }) => {
              const waits = blocked && server;
              return (
                <button key={name} type="button" className={menuItem} aria-disabled={waits || undefined}
                  onClick={() => { if (!waits) choose(act); }}>
                  {name}
                </button>
              );
            })}
          </div>
        </>
      )}

      {question && (
        <Question
          key={question.kind}
          question={question}
          checking={checking}
          repoPath={devServer.snapshot.repoPath ?? ""}
          controller={controller}
          notify={notify}
          onClosed={() => main.current?.focus()}
        />
      )}
    </div>
  );
}

function NodeNote({ controller, devServer }: Pick<Props, "controller" | "devServer">) {
  const note = nodeNote(devServer.selectedTarget, controller.environment);
  return note ? <p className="wrap-anywhere">{note}</p> : null;
}

interface QuestionProps {
  question: RunQuestion;
  checking: boolean;
  repoPath: string;
  controller: RunController;
  notify: (message: string) => void;
  onClosed: () => void;
}

const secondary = "rounded-lg px-4 py-2 hover:bg-hover";
const primary = "flex items-center gap-2 rounded-lg bg-action px-4 py-2 text-white hover:bg-action-hover";

function Question({ question, checking, repoPath, controller, notify, onClosed }: QuestionProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  const title = useId();
  const closed = useRef(onClosed);
  closed.current = onClosed;

  useEffect(() => {
    dialog.current?.showModal();
    return () => closed.current();
  }, []);

  const checkAgain = (
    <button type="button" className={primary} disabled={checking} onClick={controller.recheck}>
      {checking && <LoaderCircle className="motion-safe:animate-spin" size={15} aria-hidden="true" />}
      Verificar novamente
    </button>
  );
  const close = <button type="button" className={secondary} onClick={controller.dismiss}>Fechar</button>;

  let content: { title: string; body: ReactNode; actions: ReactNode };
  if (question.kind === "approval") {
    content = approval(question, repoPath, controller);
  } else if (question.kind === "environment") {
    const tools = missingTools(question.report);
    content = {
      title: `Falta instalar o ${tools.map(({ name }) => name).join(" e o ")}`,
      body: (
        <>
          {tools.map((tool) => <Tool key={tool.name} tool={tool} text={tool.message} notify={notify} />)}
          {question.again && !checking && (
            <p role="alert" className="text-xs text-warning">
              {tools.map(({ name, version }) => version
                ? `O ${name} encontrado ainda é antigo.`
                : `O ${name} ainda não foi encontrado.`).join(" ")}
            </p>
          )}
        </>
      ),
      actions: <>{close}{checkAgain}</>,
    };
  } else {
    content = {
      title: "Instale o Google Chrome",
      body: (
        <>
          <Tool
            tool={question.report.chrome}
            text="O app está rodando. Instale o Google Chrome para vê-lo aqui."
            notify={notify}
          />
          <p className="font-mono text-xs wrap-anywhere text-muted">{question.url}</p>
          {question.again && !checking && (
            <p role="alert" className="text-xs text-warning">O Google Chrome ainda não foi encontrado.</p>
          )}
        </>
      ),
      actions: <>{close}<CopyAddress url={question.url} notify={notify} />{checkAgain}</>,
    };
  }

  return (
    <dialog
      ref={dialog}
      className="figmify-dialog"
      aria-labelledby={title}
      onCancel={(event) => {
        event.preventDefault();
        controller.dismiss();
      }}
    >
      <div className="figmify-scroll min-h-0 space-y-4 overflow-y-auto p-6 text-[13px] leading-relaxed text-body">
        <h2 id={title} className="text-base font-semibold text-ink">{content.title}</h2>
        {content.body}
      </div>
      <div className="flex shrink-0 flex-wrap justify-end gap-2 border-t border-line px-6 py-4 text-[13px] font-medium">
        {content.actions}
      </div>
    </dialog>
  );
}

function approval(
  { target, force, notice }: Extract<RunQuestion, { kind: "approval" }>,
  repoPath: string,
  controller: RunController,
) {
  // With the script approved, only the libraries are news. When none changed, they are just missing.
  const update = target.trusted && target.install.state === "outdated";
  const install = target.trusted && !update;
  const commands = runCommands(target, force);
  return {
    title: update ? "Atualizar o projeto?" : install ? "Instalar as dependências?" : "Rodar este projeto?",
    body: (
      <>
        {notice && (
          <p role="alert" className="flex items-start gap-2 rounded-lg border border-warning/30 bg-warning/10 p-3 text-xs text-warning">
            <ShieldAlert size={14} className="mt-0.5 shrink-0" aria-hidden="true" />
            {notice}
          </p>
        )}
        <p className="wrap-anywhere">
          {update
            ? installSummary(target.install)
            : install
              ? "A instalação executa código neste computador. Continue se você confia na origem."
              : "Este projeto vai executar código neste computador. Continue se você confia na origem."}
        </p>
        {!(update && target.install.created) && (
          <div className="space-y-2 rounded-lg bg-surface p-4">
            <CommandList
              commands={commands}
              label={commands.length === 1 ? "1 comando será executado" : `${commands.length} comandos serão executados, em ordem`}
            />
            <p className="font-mono text-[11px] wrap-anywhere text-muted">
              {repoPath}{target.cwdRelative && `/${target.cwdRelative}`}
            </p>
          </div>
        )}
      </>
    ),
    actions: (
      <>
        <button type="button" className={secondary} onClick={controller.dismiss}>Cancelar</button>
        <button type="button" className={primary} onClick={controller.approve}>
          {update ? "Atualizar e rodar" : install ? "Instalar e rodar" : "Confiar e rodar"}
        </button>
      </>
    ),
  };
}

function Tool({ tool, text, notify }: { tool: ToolStatus; text: string; notify: (message: string) => void }) {
  return (
    <div className="space-y-2">
      <p>{text}</p>
      <button
        type="button"
        className="flex items-center gap-1.5 font-medium text-accent hover:underline"
        onClick={() => {
          api.openExternalPage(tool.helpUrl).catch(() => notify(`Não foi possível abrir ${tool.helpUrl}.`));
        }}
      >
        <ExternalLink size={14} aria-hidden="true" />
        Abrir a página oficial
      </button>
    </div>
  );
}

function CopyAddress({ url, notify }: { url: string; notify: (message: string) => void }) {
  const [copied, setCopied] = useState(false);
  return (
    <button
      type="button"
      className={secondary}
      onClick={async () => {
        try {
          await navigator.clipboard.writeText(url);
          setCopied(true);
        } catch {
          notify("Não foi possível copiar. Selecione o endereço e copie.");
        }
      }}
    >
      {copied ? "Endereço copiado" : "Copiar endereço"}
    </button>
  );
}
