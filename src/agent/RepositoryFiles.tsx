import { memo, useEffect, useMemo, useState } from "react";
import {
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  FileCode2,
  Folder,
  FolderGit2,
  FolderOpen,
  MessageSquarePlus,
  PanelLeftClose,
  PanelLeftOpen,
  RefreshCw,
} from "lucide-react";
import { api } from "../lib/tauri";
import { detectLanguageFromPath } from "../lib/codeHighlight";
import { HighlightedCode } from "./HighlightedCode";
import "./repositoryFiles.css";

export interface RequestedRepositoryFile {
  path: string;
  sourceKind: "repository" | "dependency" | "profile";
  content?: string | null;
  nonce: number;
}

interface Props {
  repoPath: string | null;
  onSelectRepo: () => void;
  busy: boolean;
  revision: string;
  onAsk: (relativePath: string) => void;
  requestedFile?: RequestedRepositoryFile | null;
}

// Each open folder and the selected document refresh independently. Keep existing
// results mounted during a refresh to preserve scroll and expansion state.
function useEntry<T>(
  load: (path: string) => Promise<T>,
  path: string,
  revision: string,
  enabled = true,
) {
  const [result, setResult] = useState<{ data?: T; error?: string }>({});
  useEffect(() => {
    if (!enabled) return;
    let current = true;
    load(path).then(
      (data) => { if (current) setResult({ data }); },
      (error) => { if (current) setResult({ error: String(error) }); },
    );
    return () => { current = false; };
  }, [load, path, revision, enabled]);
  return result;
}

interface FolderProps {
  path: string;
  selected: string;
  select: (path: string) => void;
  revision: string;
  autoExpandPath?: string;
}

function Directory({ path, selected, select, revision, autoExpandPath }: FolderProps) {
  const { data, error } = useEntry(api.listRepositoryDirectory, path, revision);
  const [open, setOpen] = useState<Set<string>>(() => new Set());

  useEffect(() => {
    if (!autoExpandPath || !data) return;
    const prefix = path ? path + "/" : "";
    if (!autoExpandPath.startsWith(prefix)) return;
    const rest = autoExpandPath.slice(prefix.length);
    const nextSegment = rest.includes("/") ? rest.slice(0, rest.indexOf("/")) : "";
    if (!nextSegment) return;
    if (data.entries.some((entry) => entry.directory && entry.name === nextSegment)) {
      setOpen((prev) => {
        if (prev.has(nextSegment)) return prev;
        const next = new Set(prev);
        next.add(nextSegment);
        return next;
      });
    }
  }, [autoExpandPath, data, path]);

  function toggle(name: string) {
    setOpen((prev) => {
      const next = new Set(prev);
      if (next.has(name)) next.delete(name);
      else next.add(name);
      return next;
    });
  }

  if (error) return <p role="alert">{error}</p>;
  if (!data) return <p role="status">Carregando…</p>;
  if (!data.entries.length) return <p>Sem arquivos visíveis.</p>;
  return (
    <ul>
      {data.entries.map(({ name, directory }) => {
        const child = path ? path + "/" + name : name;
        const expanded = directory && open.has(name);
        return (
          <li key={name}>
            <button
              title={child}
              aria-expanded={directory ? expanded : undefined}
              aria-current={child === selected ? "true" : undefined}
              onClick={() => directory ? toggle(name) : select(child)}
            >
              {directory ? (
                expanded ? <><ChevronDown /><FolderOpen /></> : <><ChevronRight /><Folder /></>
              ) : <FileCode2 />}
              <span className="truncate">{name}</span>
            </button>
            {expanded && (
              <Directory
                path={child}
                selected={selected}
                select={select}
                revision={revision}
                autoExpandPath={autoExpandPath}
              />
            )}
          </li>
        );
      })}
      {data.truncated && <li><p>Lista limitada a {data.entries.length} itens.</p></li>}
    </ul>
  );
}

const FileTree = memo(Directory);

interface SourceProps extends Pick<Props, "revision" | "busy" | "onAsk"> {
  path: string;
  sourceKind: "repository" | "dependency" | "profile";
  inlineContent?: string | null;
  toggleFiles: () => void;
  showFiles: boolean;
}

function Source({
  path,
  sourceKind,
  inlineContent,
  revision,
  busy,
  onAsk,
  showFiles,
  toggleFiles,
}: SourceProps) {
  const isInline = sourceKind !== "repository";
  const remote = useEntry(api.readRepositoryFile, path, revision, !isInline);
  const text = isInline ? (inlineContent ?? "") : remote.data;
  const error = isInline ? undefined : remote.error;
  const [copy, setCopy] = useState("");
  const numbers = useMemo(
    () => text?.split(/\r\n?|\n/).map((_, i) => i + 1).join("\n"),
    [text],
  );
  const language = useMemo(
    () => detectLanguageFromPath(path) ?? (sourceKind === "profile" ? "typescript" : null),
    [path, sourceKind],
  );
  useEffect(() => {
    if (!copy) return;
    const timeout = setTimeout(() => setCopy(""), 2500);
    return () => clearTimeout(timeout);
  }, [copy]);

  const label = showFiles ? "Ocultar arquivos" : "Exibir arquivos";
  const badge =
    sourceKind === "dependency"
      ? "Dependência · node_modules"
      : sourceKind === "profile"
        ? "Modelo do perfil"
        : null;

  return (
    <section className="repo-source" aria-label={path}>
      <div className="repo-bar">
        <button onClick={toggleFiles} title={label} aria-label={label} aria-expanded={showFiles}>
          {showFiles ? <PanelLeftClose /> : <PanelLeftOpen />}
        </button>
        <span className="min-w-0 flex-1 truncate" title={path}>{path}</span>
        {badge && (
          <span className="shrink-0 rounded-full border border-line bg-surface px-2 py-0.5 text-[10px] font-medium text-muted">
            {badge}
          </span>
        )}
        {text !== undefined && (
          <>
            <button
              title="Copiar conteúdo"
              aria-label="Copiar conteúdo"
              disabled={!text}
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(text);
                  setCopy("Copiado");
                } catch {
                  setCopy("Não foi possível copiar o arquivo.");
                }
              }}
            >
              {copy === "Copiado" ? <Check /> : <Copy />}
            </button>
            <button
              disabled={busy}
              onClick={() => onAsk(path)}
              title="Preparar um pedido no chat com o caminho deste arquivo"
            >
              <MessageSquarePlus />
              Pedir ao agente
            </button>
          </>
        )}
      </div>
      {copy && <div className="repo-copy" role="status">{copy}</div>}
      {error ? (
        <p className="repo-message" role="alert">
          {error}
          {path.toLowerCase().endsWith(".fig") && " Abra o arquivo .fig em Canvas & IR para ver o design."}
        </p>
      ) : !text ? (
        <p className="repo-message" role="status">
          {text === ""
            ? sourceKind === "profile"
              ? "Este componente existe apenas no perfil do Design System e ainda não foi criado no repositório."
              : "Arquivo vazio."
            : "Carregando arquivo…"}
        </p>
      ) : (
        <div className="repo-code figmify-scroll" role="region" tabIndex={0} aria-label="Conteúdo do arquivo">
          <pre aria-hidden="true">{numbers}</pre>
          <pre>
            <HighlightedCode code={text} language={language} />
          </pre>
        </div>
      )}
    </section>
  );
}

function Explorer({
  repoPath,
  busy,
  onAsk,
  revision,
  requestedFile,
}: Omit<Props, "onSelectRepo">) {
  const [selected, setSelected] = useState(
    requestedFile?.sourceKind === "repository" ? requestedFile.path : "",
  );
  const [externalFile, setExternalFile] = useState<RequestedRepositoryFile | null>(
    requestedFile && requestedFile.sourceKind !== "repository" ? requestedFile : null,
  );
  const [showFiles, setShowFiles] = useState(true);
  const [refresh, setRefresh] = useState(0);
  const version = revision + "/" + refresh;

  useEffect(() => {
    if (!requestedFile) return;
    if (requestedFile.sourceKind === "repository") {
      setExternalFile(null);
      setSelected(requestedFile.path);
    } else {
      setSelected("");
      setExternalFile(requestedFile);
    }
  }, [requestedFile?.nonce]);

  const handleSelectRepoFile = (nextPath: string) => {
    setExternalFile(null);
    setSelected(nextPath);
  };

  return (
    <section className="repo-files" aria-label="Arquivos do repositório">
      <aside hidden={!showFiles}>
        <div className="repo-bar">
          <FolderGit2 size={15} aria-hidden="true" />
          <strong className="min-w-0 flex-1 truncate" title={repoPath ?? undefined}>
            {repoPath?.split(/[\\/]/).filter(Boolean).at(-1)}
          </strong>
          <button
            title="Atualizar arquivos"
            aria-label="Atualizar arquivos"
            onClick={() => setRefresh((n) => n + 1)}
          >
            <RefreshCw />
          </button>
        </div>
        <nav className="repo-tree figmify-scroll" aria-label="Pastas e arquivos">
          <FileTree
            path=""
            selected={selected}
            select={handleSelectRepoFile}
            revision={version}
            autoExpandPath={selected || undefined}
          />
        </nav>
      </aside>
      {externalFile ? (
        <Source
          key={`ext:${externalFile.path}:${externalFile.nonce}`}
          path={externalFile.path}
          sourceKind={externalFile.sourceKind}
          inlineContent={externalFile.content}
          revision={version}
          busy={busy}
          onAsk={onAsk}
          showFiles={showFiles}
          toggleFiles={() => setShowFiles(!showFiles)}
        />
      ) : selected ? (
        <Source
          key={selected}
          path={selected}
          sourceKind="repository"
          revision={version}
          busy={busy}
          onAsk={onAsk}
          showFiles={showFiles}
          toggleFiles={() => setShowFiles(!showFiles)}
        />
      ) : (
        <div className="repo-message">
          <FileCode2 size={32} strokeWidth={1.5} aria-hidden="true" />
          <strong>Selecione um arquivo</strong>
          Consulte o código e peça ajustes no chat.
        </div>
      )}
    </section>
  );
}

export function RepositoryFiles({
  repoPath,
  onSelectRepo,
  busy,
  revision,
  onAsk,
  requestedFile,
}: Props) {
  if (!repoPath) {
    return (
      <div className="repo-message">
        <FolderGit2 size={32} strokeWidth={1.5} aria-hidden="true" />
        <strong>Abra a pasta do projeto</strong>
        <button className="primary" onClick={onSelectRepo} disabled={busy}>
          Selecionar repositório
        </button>
      </div>
    );
  }
  return (
    <Explorer
      key={repoPath}
      repoPath={repoPath}
      busy={busy}
      onAsk={onAsk}
      revision={revision}
      requestedFile={requestedFile}
    />
  );
}
