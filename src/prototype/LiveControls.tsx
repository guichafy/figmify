import type { ReactNode } from "react";
import type { FigNode } from "../types";
import { rgbaToCss } from "../canvas/DomSvgRenderer";

export type ControlValue = string | number | boolean;
export type PlayableLayer = { label: string; control?: ReactNode };

const keys = ["switch", "checkbox", "slider", "tabs", "input", "textarea", "select"] as const;
type Kind = typeof keys[number];

function parts(node: FigNode) {
  return (node.instanceRef?.componentKey || node.componentKey || "").toLowerCase().split("/");
}

/** Only allow known library controls. Never mount source code from a project into the Studio. */
export function controlKind(node: FigNode): Kind | undefined {
  if (!node.instanceRef && node.nodeType !== "INSTANCE") return;
  const [key] = parts(node);
  return keys.find((name) => key === `shadcn:${name}`);
}

function texts(node: FigNode): FigNode[] {
  if (!node.visible) return [];
  return node.text ? [node] : node.children.flatMap(texts);
}

export function addControls(layers: Map<string, PlayableLayer>, node: FigNode,
  values: Record<string, ControlValue>, setValue: (id: string, value: ControlValue) => void) {
  if (!node.visible) return;
  const kind = node.liveControl && controlKind(node);
  if (kind) {
    layers.set(node.id, { label: node.name, control: <Control node={node} kind={kind}
      value={values[node.id]} change={(next) => setValue(node.id, next)} /> });
    return;
  }
  for (const child of node.children) addControls(layers, child, values, setValue);
}

function Control({ node, kind, value, change }: {
  node: FigNode; kind: Kind; value?: ControlValue; change: (value: ControlValue) => void;
}) {
  const [, variant, flag] = parts(node);
  const props = node.variantProperties ?? {};
  const disabled = (props.disabled ?? flag) === "true" || (props.state ?? variant) === "disabled";
  const labels = texts(node);
  const ink = labels[0]?.fills.find((paint) => paint.visible && paint.color)?.color;
  const foreground = ink ? rgbaToCss(ink) : "#475569";
  const label = labels[0]?.text?.characters || node.name;
  const style = { color: foreground, fontSize: labels[0]?.text?.fontSize ?? 14, lineHeight: 1.2 };
  const accessibleName = node.name.includes("=") ? (kind === "tabs" ? "Abas" : label.split("|")[0].trim()) : node.name;
  const shared = { "aria-label": accessibleName, disabled, style };
  const field = "h-full w-full select-text rounded-[inherit] bg-transparent px-3 outline-offset-[-3px] focus-visible:outline-2 focus-visible:outline-blue-500";
  if (kind === "switch" || kind === "checkbox") {
    const checked = value === undefined ? (props.checked ?? variant) === "true" : value === true;
    const toggle = kind === "switch";
    return <label style={style} className="flex h-full w-full cursor-pointer items-center gap-2 rounded-sm focus-within:outline-2 focus-within:outline-blue-500">
      <input type="checkbox" role={toggle ? "switch" : undefined} disabled={disabled} checked={checked}
        onChange={(e) => change(e.target.checked)}
        className={toggle ? "h-5 w-9 shrink-0 cursor-pointer appearance-none rounded-full bg-slate-300 p-0.5 before:block before:size-4 before:rounded-full before:bg-white checked:bg-blue-600 checked:before:translate-x-4" : "size-4 shrink-0 accent-blue-600"} />
      <span className="truncate">{label}</span>
    </label>;
  }
  if (kind === "slider") {
    return <input {...shared} className="h-full w-full accent-blue-600" type="range" min={0} max={100}
      value={Number(value ?? 50)} onChange={(e) => change(e.target.valueAsNumber)} />;
  }
  if (kind === "tabs") {
    const labelsText = labels.map((item) => item.text!.characters);
    const tabs = labelsText.length > 1 ? labelsText : ["Visão geral", "Análises", "Relatórios"];
    const active = Number(value ?? ((props.activeTab ?? variant) === "second" ? 1 : 0));
    return <div role="tablist" aria-label={accessibleName} style={style} className="flex h-full w-full gap-1 p-1">
      {tabs.map((tab, i) => <button key={i} type="button" role="tab" disabled={disabled} tabIndex={active === i ? 0 : -1}
        aria-selected={active === i} className="min-w-0 flex-1 truncate rounded-md px-1 aria-selected:bg-white aria-selected:text-slate-900 aria-selected:shadow-sm focus-visible:outline-2 focus-visible:outline-blue-500"
        onClick={() => change(i)} onKeyDown={(e) => {
          const next = e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1
            : e.key === "ArrowLeft" ? (i + tabs.length - 1) % tabs.length : e.key === "ArrowRight" ? (i + 1) % tabs.length : null;
          if (next === null) return;
          e.preventDefault();
          change(next);
          e.currentTarget.parentElement?.querySelectorAll("button")[next]?.focus();
        }}>{tab}</button>)}
    </div>;
  }
  if (kind === "select") {
    const [placeholder, ...options] = label.split("|").map((item) => item.trim()).filter(Boolean);
    return <select {...shared} className={field} value={String(value ?? "")} onChange={(e) => change(e.target.value)}>
      <option value="" disabled>{placeholder}</option>
      {(options.length ? options : ["Opção 1", "Opção 2", "Opção 3"]).map((option, i) => <option key={i}>{option}</option>)}
    </select>;
  }
  return kind === "textarea"
    ? <textarea {...shared} className={field + " resize-none py-2"} placeholder={label} value={String(value ?? "")} onChange={(e) => change(e.target.value)} />
    : <input {...shared} className={field} placeholder={label} value={String(value ?? "")} onChange={(e) => change(e.target.value)} />;
}
