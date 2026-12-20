import type { FigNode, Paint, ParsedFigDocument } from "../types";

function paintToCss(paints: Paint[]): string | undefined {
  const solid = paints.find(
    (p) => p.visible && p.paintType === "SOLID" && p.color
  );
  if (!solid?.color) return undefined;
  const r = Math.round(solid.color.r * 255);
  const g = Math.round(solid.color.g * 255);
  const b = Math.round(solid.color.b * 255);
  const a = +(solid.color.a * solid.opacity).toFixed(3);
  return `rgba(${r}, ${g}, ${b}, ${a})`;
}

export interface ResolvedFigmaTarget {
  node: FigNode;
  docName: string;
  docRole: ParsedFigDocument["role"];
}

/**
 * Find the best visual `FigNode` (preferring master `SYMBOL` from a DesignSystem `.fig`,
 * then matching `INSTANCE` from loaded screens) for a given `componentKey` or Figma name.
 */
export function findFigmaNodeForPreview(
  documents: ParsedFigDocument[],
  componentKey: string | null | undefined,
  figmaNamePattern: string
): ResolvedFigmaTarget | null {
  const needle = figmaNamePattern.trim().toLowerCase();
  const isWildcard = needle.endsWith("*");
  const prefix = isWildcard ? needle.slice(0, -1) : needle;

  const matches = (node: FigNode): boolean => {
    const key = node.componentKey ?? node.instanceRef?.componentKey;
    if (componentKey && key && key === componentKey) return true;
    const candidates = [node.name, node.instanceRef?.componentName ?? ""]
      .filter(Boolean)
      .map((s) => s.toLowerCase());
    return candidates.some((c) =>
      isWildcard ? c.startsWith(prefix) : c === needle
    );
  };

  let fallbackInstance: ResolvedFigmaTarget | null = null;

  const searchNode = (
    node: FigNode,
    doc: ParsedFigDocument
  ): ResolvedFigmaTarget | null => {
    if (
      (node.nodeType === "SYMBOL" || node.isComponentSet) &&
      matches(node)
    ) {
      return { node, docName: doc.name, docRole: doc.role };
    }
    if (!fallbackInstance && node.nodeType === "INSTANCE" && matches(node)) {
      fallbackInstance = { node, docName: doc.name, docRole: doc.role };
    }
    for (const child of node.children) {
      const found = searchNode(child, doc);
      if (found) return found;
    }
    return null;
  };

  // Pass 1: Search DesignSystem documents first for master SYMBOLs
  for (const doc of documents) {
    if (doc.role !== "design_system") continue;
    for (const page of doc.pages) {
      const hit = searchNode(page, doc);
      if (hit) return hit;
    }
  }

  // Pass 2: Search all remaining documents
  for (const doc of documents) {
    if (doc.role === "design_system") continue;
    for (const page of doc.pages) {
      const hit = searchNode(page, doc);
      if (hit) return hit;
    }
  }

  return fallbackInstance;
}

interface FigmaMiniPreviewProps {
  node: FigNode | null;
  maxWidth?: number;
  maxHeight?: number;
  fallbackLabel?: string;
}

/**
 * Auto-scaled visual preview of a decoded Figma node (SYMBOL, INSTANCE, or FRAME).
 */
export function FigmaMiniPreview({
  node,
  maxWidth = 340,
  maxHeight = 160,
  fallbackLabel,
}: FigmaMiniPreviewProps) {
  if (!node) {
    return (
      <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-slate-700 bg-[#0b0d14]/70 px-6 py-5 text-center">
        <span className="font-mono text-xs text-slate-400">
          {fallbackLabel || "Nenhum nó .fig correspondente"}
        </span>
        <span className="mt-1 text-[10px] text-slate-500">
          Carregue o .fig do Design System ou selecione uma instância do frame
        </span>
      </div>
    );
  }

  const w = Math.max(node.width, 32);
  const h = Math.max(node.height, 24);
  const scale = Math.min(1, maxWidth / w, maxHeight / h);

  return (
    <div
      style={{
        width: Math.round(w * scale),
        height: Math.round(h * scale),
      }}
      className="relative shrink-0"
    >
      <div
        style={{
          width: w,
          height: h,
          transform: `scale(${scale})`,
          transformOrigin: "top left",
        }}
        className="pointer-events-none relative select-none"
      >
        <MiniNode node={node} isRoot />
      </div>
    </div>
  );
}

function MiniNode({ node, isRoot }: { node: FigNode; isRoot?: boolean }) {
  if (!node.visible) return null;

  const bg = paintToCss(node.fills);
  const borderColor = paintToCss(node.strokes);

  const overrides = node.instanceRef?.overrides ?? {};
  const overrideValues = Object.values(overrides).filter(
    (v): v is string => typeof v === "string"
  );

  const style: React.CSSProperties = {
    position: isRoot ? "relative" : "absolute",
    left: isRoot ? 0 : node.x,
    top: isRoot ? 0 : node.y,
    width: Math.max(node.width, 16),
    height: Math.max(node.height, 16),
    backgroundColor: node.nodeType === "TEXT" ? "transparent" : bg,
    border: borderColor
      ? `${Math.max(node.strokeWeight, 1)}px solid ${borderColor}`
      : undefined,
    borderRadius: node.cornerRadius || undefined,
    opacity: node.opacity,
    boxSizing: "border-box",
  };

  return (
    <div style={style}>
      {node.nodeType === "TEXT" && node.text && (
        <div
          style={{
            color: bg ?? "#F1F5F9",
            fontFamily: node.text.fontFamily,
            fontSize: node.text.fontSize,
            fontWeight: node.text.fontWeight,
            lineHeight: node.text.lineHeight
              ? `${node.text.lineHeight}px`
              : "1.35",
            textAlign:
              node.text.textAlign === "CENTER"
                ? "center"
                : node.text.textAlign === "RIGHT"
                  ? "right"
                  : "left",
          }}
          className="h-full w-full overflow-hidden"
        >
          {node.text.characters}
        </div>
      )}

      {(node.nodeType === "INSTANCE" || node.nodeType === "SYMBOL") &&
        node.children.length === 0 && (
          <div className="flex h-full w-full flex-col justify-center overflow-hidden px-3.5 py-2">
            {overrideValues.length >= 2 ? (
              <>
                <span className="truncate text-[11px] font-medium text-slate-400">
                  {overrideValues[0]}
                </span>
                <span className="mt-1 truncate text-xl font-bold text-slate-100">
                  {overrideValues[1]}
                </span>
              </>
            ) : (
              <span
                className={`truncate text-xs font-semibold ${
                  node.name.includes("Input")
                    ? "font-normal text-slate-400"
                    : node.name.includes("Badge")
                      ? "text-center text-[11px] text-emerald-300"
                      : "text-center text-slate-100"
                }`}
              >
                {overrideValues[0] ?? node.name.split("/").slice(-1)[0]}
              </span>
            )}
          </div>
        )}

      {node.children.map((child) => (
        <MiniNode key={child.id} node={child} />
      ))}
    </div>
  );
}
