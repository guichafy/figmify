import { useEffect, useState } from "react";
import { ArrowRight, Copy, Play, Plus, Trash2 } from "lucide-react";
import { hasStateActions } from "../lib/prototypeState";
import { controlKind } from "./LiveControls";
import { layerTrail, variantsFor } from "../lib/interactive";
import { BACK, DEFAULT_WAIT, NAVIGATE, SWAP, flowsOf, isEditable, linkedLayers, newLink, screenOf, screensOf, targetsOf, triggersFor } from "../lib/prototype";
import type { EditorOp, FigNode, NodePatch, ParsedFigDocument, PrototypeLink } from "../types";

interface PrototypePanelProps {
  doc: ParsedFigDocument;
  node: FigNode;
  onDispatchOps: (label: string, ops: EditorOp[], coalesceKey?: string) => Promise<string | null>;
  onSelectNode: (nodeId: string) => void;
  onAddScreen: (duplicate: boolean) => void;
  onPlay: () => void;
}

const SIDES = [["RIGHT", "da direita"], ["LEFT", "da esquerda"], ["TOP", "de cima"], ["BOTTOM", "de baixo"]];
const TRANSITIONS: [string, string][] = [
  ["INSTANT_TRANSITION", "Instantânea"],
  ["DISSOLVE", "Dissolver"],
  ...[["MOVE", "Entrar"], ["PUSH", "Empurrar"], ["SLIDE", "Deslizar"]].flatMap(([kind, label]) =>
    SIDES.map(([side, from]): [string, string] => [`${kind}_FROM_${side}`, `${label} ${from}`])),
];
const EASINGS: [string, string][] = [
  ["OUT_CUBIC", "Desacelerar"],
  ["IN_CUBIC", "Acelerar"],
  ["INOUT_CUBIC", "Acelerar e desacelerar"],
  ["LINEAR", "Linear"],
];
const FIGMA_ACTIONS: Record<string, string> = {
  NAVIGATE: "Ir para uma tela",
  BACK: "Voltar",
  OVERLAY: "Abrir overlay",
  SWAP: "Trocar overlay",
  SWAP_STATE: "Trocar variante",
  SCROLL_TO: "Rolar até uma seção",
  CLOSE: "Fechar overlay",
  URL: "Abrir link",
  SET_VARIABLE: "Definir variável",
  SET_VARIABLE_MODE: "Trocar modo de variável",
  CONDITIONAL: "Ação condicional",
  MULTIPLE: "Várias ações",
};

const TRIGGERS: Record<string, string> = {
  ON_CLICK: "Ao clicar",
  ON_HOVER: "Ao passar o mouse",
  ON_PRESS: "Ao pressionar",
  MOUSE_IN: "Ao entrar com o mouse",
  MOUSE_ENTER: "Ao entrar com o mouse",
  MOUSE_OUT: "Ao sair com o mouse",
  MOUSE_LEAVE: "Ao sair com o mouse",
  MOUSE_DOWN: "Ao apertar o botão do mouse",
  MOUSE_UP: "Ao soltar o botão do mouse",
  DRAG: "Ao arrastar",
  AFTER_TIMEOUT: "Após um intervalo",
  ON_KEY_DOWN: "Ao pressionar uma tecla",
};

const field = "w-full rounded-md border border-line bg-workspace px-2 py-1.5 text-xs text-ink";
const smallButton = "flex items-center justify-center gap-1.5 rounded-md border border-line bg-workspace px-2 py-1.5 text-[11px] font-medium text-body hover:border-edge hover:text-ink disabled:hover:border-line";

/** Text committed on Enter or blur, so typing does not fill the undo history. */
function DraftInput({ value, onCommit, ...props }: {
  value: string;
  onCommit: (value: string) => void;
} & Omit<React.InputHTMLAttributes<HTMLInputElement>, "value" | "onChange">) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  return (
    <input {...props} className={field} value={draft} onChange={(event) => setDraft(event.target.value)}
      onBlur={() => {
        if (draft.trim() && draft !== value) onCommit(draft.trim());
        else setDraft(value);
      }}
      onKeyDown={(event) => { if (event.key === "Enter") event.currentTarget.blur(); }} />
  );
}

export function PrototypePanel({ doc, node, onDispatchOps, onSelectNode, onAddScreen, onPlay }: PrototypePanelProps) {
  const screens = screensOf(doc);
  const screen = screenOf(doc, node.id);
  const targets = screen ? targetsOf(doc, screen.id) : [];
  const links = node.interactions ?? [];
  const inherited = links.some((link) => link.inherited);
  const layers = screen ? linkedLayers(screen) : [];
  const variants = variantsFor(doc, node.id);
  // Swapping to the variant that is already there would do nothing.
  const inPlace = new Set((screen ? layerTrail(screen, node.id) : []).flatMap((item) => [item.id, item.instanceRef?.symbolId]));
  const otherVariants = variants.filter((item) => !inPlace.has(item.id));
  const destinationOf = (layer: FigNode, link: PrototypeLink) => (link.action === BACK ? "Tela anterior"
    : !isEditable(link) ? FIGMA_ACTIONS[link.action] ?? "Outra ação"
      : (link.action === SWAP ? variantsFor(doc, layer.id) : screens).find((item) => item.id === link.destinationId)?.name ?? "Sem destino");

  const patch = (label: string, change: NodePatch, key?: string) =>
    void onDispatchOps(label, [{ op: "update_node", nodeId: node.id, patch: change }], key);
  // Rust turns inherited links into own links when the list changes.
  const save = (label: string, next: PrototypeLink[]) => patch(label, {
    interactions: next.map((link) => ({ ...link, inherited: false })),
  });
  const edit = (index: number, change: Partial<PrototypeLink>) =>
    save("Editar ligação", links.map((link, i) => (i === index ? { ...link, ...change } : link)));

  return (
    <div className="divide-y divide-line text-xs">
      <section className="space-y-2 p-3.5">
        <button type="button" onClick={onPlay}
          className="flex w-full items-center justify-center gap-2 rounded-lg bg-action px-3 py-2 font-medium text-white hover:bg-action-hover">
          <Play size={14} aria-hidden="true" /> Reproduzir
        </button>
        <div className="grid grid-cols-2 gap-2">
          <button type="button" disabled={!screen} onClick={() => onAddScreen(false)} className={smallButton}>
            <Plus size={13} aria-hidden="true" /> Nova tela
          </button>
          <button type="button" disabled={!screen} onClick={() => onAddScreen(true)} className={smallButton}>
            <Copy size={13} aria-hidden="true" /> Duplicar tela
          </button>
        </div>
      </section>

      {controlKind(node) && (
        <section className="space-y-2 p-3.5">
          <label className="flex items-center gap-2 font-medium text-body">
            <input type="checkbox" checked={!!node.liveControl}
              onChange={(e) => patch("Alternar controle interativo", { liveControl: e.target.checked })} />
            Controle interativo
          </label>
          <p className="text-[11px] text-muted">O valor existe durante a reprodução e volta ao inicial quando você reinicia o fluxo.</p>
          {controlKind(node) === "select" && <p className="text-[11px] text-muted">Separe as opções no texto da instância. Exemplo “Cidade | Recife | Curitiba”.</p>}
        </section>
      )}

      {screen?.id === node.id && (
        <section className="space-y-2 p-3.5" aria-label="Fluxo">
          <h3 className="text-[11px] font-semibold text-body">Fluxo</h3>
          {node.flowStart ? (
            <>
              <DraftInput aria-label="Nome do fluxo" value={node.flowStart.name}
                onCommit={(name) => patch("Renomear fluxo", { flowStart: { ...node.flowStart!, name } })} />
              <button type="button" className={smallButton} onClick={() => patch("Remover fluxo", { clearFlowStart: true })}>
                Remover fluxo
              </button>
            </>
          ) : (
            <button type="button" className={smallButton}
              onClick={() => patch("Iniciar fluxo", { flowStart: { name: `Fluxo ${flowsOf(doc).length + 1}` } })}>
              Iniciar fluxo aqui
            </button>
          )}
        </section>
      )}

      <section className="space-y-2.5 p-3.5" aria-label="Ligações da camada">
        <h3 className="text-[11px] font-semibold text-body">Ligações desta camada</h3>
        {inherited && (
          <p className="leading-relaxed text-muted">
            Ligações herdadas do componente. Ao editar, esta instância passa a ter ligações próprias.
          </p>
        )}
        {links.map((link, index) => (
          <LinkEditor key={link.id || index} index={index} link={link} targets={targets}
            variants={variants.filter((item) => !inPlace.has(item.id) || item.id === link.destinationId)}
            triggers={triggersFor(link.action, node, screen?.id === node.id)}
            missing={!!link.destinationId && !(link.action === SWAP ? variants : screens).some((item) => item.id === link.destinationId)}
            onEdit={(change) => edit(index, change)}
            onRemove={inherited ? undefined : () => save("Remover ligação", links.filter((_, i) => i !== index))} />
        ))}
        <button type="button" disabled={!screen || !(targets.length || otherVariants.length)} className={`${smallButton} w-full`}
          onClick={() => save("Adicionar ligação", [...links, targets.length
            ? newLink(targets[0].id) : { ...newLink(otherVariants[0].id), action: SWAP }])}>
          <Plus size={13} aria-hidden="true" /> Adicionar ligação
        </button>
        {!targets.length && !otherVariants.length && (
          <p className="leading-relaxed text-muted">Crie outra tela nesta página para ter um destino.</p>
        )}
      </section>

      {layers.length > 0 && (
        <section className="p-3.5" aria-label="Ligações desta tela">
          <h3 className="mb-1.5 text-[11px] font-semibold text-body">Camadas com ligação nesta tela</h3>
          <ul>
            {layers.map((layer) => {
              const link = layer.interactions![0];
              return (
                <li key={layer.id}>
                  <button type="button" onClick={() => onSelectNode(layer.id)} aria-current={layer.id === node.id || undefined}
                    className="flex w-full items-center gap-1.5 rounded-md px-1.5 py-1.5 text-left text-body hover:bg-hover aria-[current=true]:text-accent">
                    <span className="min-w-0 flex-1 truncate">{layer.name}</span>
                    <ArrowRight size={12} className="shrink-0 text-muted" aria-hidden="true" />
                    <span className="max-w-[50%] truncate text-muted">
                      {destinationOf(layer, link)}
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
        </section>
      )}
    </div>
  );
}

function LinkEditor({ index, link, targets, variants, triggers, missing, onEdit, onRemove }: {
  index: number;
  link: PrototypeLink;
  targets: FigNode[];
  variants: FigNode[];
  triggers: string[];
  missing: boolean;
  onEdit: (change: Partial<PrototypeLink>) => void;
  onRemove?: () => void;
}) {
  const editable = isEditable(link);
  const swaps = link.action === SWAP;
  const destinations = swaps ? variants : targets;
  // Figma only fades between variants. The directions belong to screens.
  const transitions = swaps ? TRANSITIONS.slice(0, 2) : TRANSITIONS;
  const changeAction = (action: string) => {
    const [first] = action === SWAP ? variants : action === NAVIGATE ? targets : [];
    const directional = action === SWAP && !TRANSITIONS.slice(0, 2).some(([id]) => id === link.transition);
    onEdit({
      action, destinationId: first?.id ?? null,
      ...(directional && { transition: "INSTANT_TRANSITION" }),
      // Hover and press go back by themselves, so they only work with variants.
      ...(action !== SWAP && !isEditable({ ...link, action }) && { trigger: "ON_CLICK" }),
    });
  };
  const known = transitions.some(([id]) => id === link.transition);
  const knownEasing = EASINGS.some(([id]) => id === link.easing);
  return (
    <fieldset aria-label={`Ligação ${index + 1}`} className="space-y-2 rounded-lg border border-line p-2.5">
      <div className="flex items-start justify-between gap-2">
        {editable ? (
          <Labeled label="Gatilho">
            <select className={field} value={link.trigger} onChange={(event) => onEdit({
              trigger: event.target.value, timeoutMs: event.target.value === "AFTER_TIMEOUT" ? link.timeoutMs ?? DEFAULT_WAIT : null,
            })}>
              {[...new Set([...triggers, link.trigger])].map((id) => <option key={id} value={id}>{TRIGGERS[id]}</option>)}
            </select>
          </Labeled>
        ) : (
          <p className="leading-relaxed text-body">
            {TRIGGERS[link.trigger] ?? "Outro gatilho"}: <strong className="font-semibold">{FIGMA_ACTIONS[link.action] ?? "Outra ação"}</strong>
            <br />
            <span className="text-muted">{hasStateActions(link) ? "Usa o estado local da reprodução. O arquivo original fica preservado." : "Criada no Figma. Fica preservada no arquivo, mas ainda não é reproduzida aqui."}</span>
          </p>
        )}
        {onRemove && (
          <button type="button" onClick={onRemove} aria-label="Remover ligação" title="Remover ligação"
            className="shrink-0 rounded p-1.5 text-muted hover:bg-hover hover:text-danger">
            <Trash2 size={13} aria-hidden="true" />
          </button>
        )}
      </div>
      {editable && link.trigger === "AFTER_TIMEOUT" && (
        <Labeled label="Intervalo (ms)">
          <DraftInput type="number" min={0} max={60000} step={100} value={String(link.timeoutMs ?? DEFAULT_WAIT)}
            onCommit={(value) => onEdit({ timeoutMs: Math.min(60000, Math.max(0, Number(value) || 0)) })} />
        </Labeled>
      )}
      {editable && (
        <Labeled label="Ação">
          <select className={field} value={link.action} onChange={(event) => changeAction(event.target.value)}>
            <option value={NAVIGATE} disabled={!targets.length}>Ir para uma tela</option>
            <option value={BACK}>Voltar</option>
            {(swaps || variants.length > 0) && <option value={SWAP}>Trocar variante</option>}
          </select>
        </Labeled>
      )}
      {editable && link.action !== BACK && (
        <>
          <Labeled label={swaps ? "Variante" : "Destino"}>
            <select className={field} value={missing ? "" : link.destinationId ?? ""}
              onChange={(event) => onEdit({ destinationId: event.target.value })}>
              {(missing || !link.destinationId) && <option value="" disabled>{swaps ? "Escolha uma variante" : "Escolha uma tela"}</option>}
              {destinations.map((target) => <option key={target.id} value={target.id}>{target.name}</option>)}
            </select>
          </Labeled>
          {missing && (
            <p role="alert" className="text-danger">
              {swaps ? "A variante de destino não está neste componente. Escolha outra." : "A tela de destino foi excluída. Escolha outra."}
            </p>
          )}
          <Labeled label="Transição">
            <select className={field} value={link.transition} onChange={(event) => onEdit({ transition: event.target.value })}>
              {!known && (
                <option value={link.transition}>
                  {link.transition === "SMART_ANIMATE" ? "Smart Animate" : "Transição do Figma"} (reproduz como Dissolver)
                </option>
              )}
              {transitions.map(([id, label]) => <option key={id} value={id}>{label}</option>)}
            </select>
          </Labeled>
          {link.transition !== "INSTANT_TRANSITION" && (
            <div className="grid grid-cols-2 gap-2">
              <Labeled label="Duração (ms)">
                <DraftInput type="number" min={0} max={10000} step={50} value={String(link.durationMs)}
                  onCommit={(value) => onEdit({ durationMs: Math.min(10000, Math.max(0, Number(value) || 0)) })} />
              </Labeled>
              <Labeled label="Ritmo">
                <select className={field} value={link.easing} onChange={(event) => onEdit({ easing: event.target.value })}>
                  {!knownEasing && <option value={link.easing}>Curva do Figma (reproduz como Desacelerar)</option>}
                  {EASINGS.map(([id, label]) => <option key={id} value={id}>{label}</option>)}
                </select>
              </Labeled>
            </div>
          )}
        </>
      )}
    </fieldset>
  );
}

function Labeled({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="block min-w-0 flex-1">
      <span className="mb-1 block text-[11px] text-muted">{label}</span>
      {children}
    </label>
  );
}
