import { useEffect, useMemo, useState } from "react";
import { RefreshCw } from "lucide-react";
import type { DesignSystemProfile, DesignToken, FigNode, RepoTokenEntry, UpdateDsTokenConfigInput } from "../types";
import { matchingColorToken, resolveRepoColor, solidBackground } from "../lib/connectColor";
import { api } from "../lib/tauri";
import { hasSimulatedPreview } from "../lib/componentWorkbench";

export interface ColorActions {
  tokens: DesignToken[];
  active: boolean;
  onOpenTokens: (filter?: string) => void;
  onAdjustColor: (prompt: string) => void;
  onSaveTokenConfig: (input: UpdateDsTokenConfigInput) => Promise<void>;
}

// Compare opaque sRGB pixels, including literals such as oklch() used by Tailwind.
function toHex(value: string | null) {
  if (!value || !/^(?:#[\da-f]{3,8}|(?:rgba?|hsla?|oklch|oklab)\([\d.,%+\s/-]+\))$/i.test(value) ||
    !CSS.supports("color", value)) return null;
  const ctx = document.createElement("canvas").getContext("2d");
  if (!ctx) return null;
  ctx.fillStyle = value;
  ctx.fillRect(0, 0, 1, 1);
  const [r, g, b, a] = ctx.getImageData(0, 0, 1, 1).data;
  return a === 255 ? "#" + [r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("").toUpperCase() : null;
}

function swatch(color: string) {
  return <span className="inline-flex items-center gap-1.5 font-mono text-ink">
    <span className="size-4 rounded border border-line" style={{ backgroundColor: color }} />{color}
  </span>;
}

export function useConnectColor({ node, profile, component, importPath, tokens, active, onAdjustColor, onOpenTokens, onSaveTokenConfig, notify }: ColorActions & {
  node?: FigNode;
  profile: DesignSystemProfile | null;
  component: string;
  importPath: string;
  notify: (message: string) => void;
}) {
  const fill = solidBackground(node);
  const [colors, setColors] = useState<RepoTokenEntry[]>([]);
  const [revision, setRevision] = useState(0);
  const [status, setStatus] = useState("");
  const [choice, setChoice] = useState<string | null>(null);
  const [simulate, setSimulate] = useState(false);
  const [saving, setSaving] = useState(false);
  const enabled = active && !!fill;
  useEffect(() => {
    if (!enabled) return;
    let canceled = false;
    setChoice(null);
    setSimulate(false);
    setColors([]);
    setStatus("Lendo cores…");
    api.scanRepoTokens().then((scan) => {
      if (canceled) return;
      const found = scan.repoTokens.filter((item) => item.tokenType === "color");
      setColors(found);
      setStatus(found.length ? "" : "Nenhum token de cor detectado.");
    }).catch(() => {
      if (!canceled) setStatus("Não foi possível ler as cores do projeto.");
    });
    return () => { canceled = true; };
  }, [enabled, revision]);
  useEffect(() => {
    setChoice(null);
    setSimulate(false);
  }, [node?.id, node?.docId, fill?.hex, component, importPath]);

  const matched = fill && matchingColorToken(tokens, fill.hex, fill.variable);
  const slug = fill?.hex.slice(1).toLowerCase();
  // A literal paint can become a local reference only through an explicit save.
  const reference: DesignToken | null = fill && !matched && !fill.variable &&
    !tokens.some((item) => item.cssVar === `--observed-${slug}`) ? {
      id: `observed-${slug}`, name: `Observed/${slug}`, cssVar: `--observed-${slug}`,
      collection: "Cores observadas", tokenType: "color", value: fill.hex,
      sourceDoc: node?.docId ?? "", sourceKind: "profile",
    } : null;
  const token = matched ?? reference;
  const config = profile?.tokenConfig;
  const mapping = config?.mappings.find((m) => m.figmaTokenName.toLowerCase() === token?.name.toLowerCase());
  const mapped = mapping?.codeToken ?? token?.mappedCodeToken;
  const mode = Object.entries(token?.modeValues ?? {}).find(([, value]) => value.toUpperCase() === fill?.hex)?.[0];
  const code = mapped?.replace(/^var\((--[\w-]+)\)$/, "$1");
  const candidates = colors.filter((item) => item.name === code);
  const matching = candidates.filter((item) => item.mode === mode);
  const linked = candidates.length === 1 ? candidates[0] : matching.length === 1 ? matching[0] : null;
  const suggested = useMemo(() => {
    if (mapped || !fill) return null;
    const exact = colors.filter((item) => item.value.toUpperCase() === fill.hex);
    return exact.length === 1 ? exact[0] : null;
  }, [colors, mapped, fill?.hex]);
  const selected = choice === null ? linked : colors[Number(choice)] ?? null;
  const hex = useMemo(() => selected && toHex(resolveRepoColor(selected, colors)), [selected, colors]);
  const canSimulate = hasSimulatedPreview(component);
  const previewColor = canSimulate ? (simulate ? fill?.hex : hex) ?? undefined : undefined;
  const button = "rounded-md border border-line bg-panel px-2.5 py-1.5 text-xs font-medium text-body hover:border-accent disabled:opacity-50";

  async function save() {
    if (!config || !selected || !token) return;
    setSaving(true);
    try {
      const next = {
        id: mapping?.id ?? `manual-${token.cssVar.replace(/^--/, "")}`,
        figmaTokenName: token.name, figmaCollection: token.collection || null,
        tokenType: token.tokenType, codeToken: selected.name, modeValues: token.modeValues ?? {},
        usageHint: selected.name.startsWith("--") ? `var(${selected.name})` : null,
        source: "manual", notes: mapping?.notes ?? null,
      };
      await onSaveTokenConfig({
        tokenConfig: { ...config, mappings: [...config.mappings.filter((m) => m !== mapping), next] },
        ...(reference ? { referenceTokens: [...(profile?.referenceTokens ?? []), reference] } : {}),
      });
      notify("Vínculo salvo em Tokens. Os estilos do projeto permanecem iguais.");
    } catch (err) {
      notify(String(err));
    } finally {
      setSaving(false);
    }
  }

  const panel = (
    <section aria-label="Cor de fundo" className="flex flex-wrap items-center gap-x-4 gap-y-2 rounded-xl border border-line bg-panel px-4 py-3 text-xs text-muted">
      {fill ? <>
        <div className="flex items-center gap-2">
          <strong className="text-body">Figma</strong>{swatch(fill.hex)}
          <span className="max-w-40 truncate" title={matched?.name}>{matched?.name ?? "Cor da camada"}</span>
        </div>
        <div className="flex items-center gap-2">
          <select aria-label="Token de cor no código" className="max-w-60 rounded-md border border-line bg-workspace px-2 py-1.5 text-body"
            value={selected ? colors.indexOf(selected) : ""} onChange={(event) => {
              setChoice(event.target.value || null);
              setSimulate(false);
            }}>
            <option value="">{status || (mapped ? `${mapped} · verificar modo ou origem` : "Escolher token do código")}</option>
            {colors.map((item, i) => <option key={i} value={i}>{item.name} · {item.mode} · {item.value} · {item.filePath}</option>)}
          </select>
          <button aria-label="Reler cores do repositório" onClick={() => setRevision((v) => v + 1)}><RefreshCw size={14} /></button>
          {!selected && suggested && <button className={button} onClick={() => {
            setChoice(String(colors.indexOf(suggested)));
            setSimulate(false);
          }}>Usar {suggested.name} · mesma cor</button>}
          {hex && swatch(hex)}
          {hex ? <strong className={hex === fill.hex ? "text-success" : "text-warning"}>
            {hex === fill.hex ? "Cores iguais" : "Cores diferentes"}
          </strong> : selected && "Cor não resolvida"}
        </div>
        {selected && token && selected.name !== code && <button className={button} disabled={saving || !config} onClick={save}>
          {reference ? "Criar referência e vincular" : mapping ? "Atualizar vínculo de cor" : "Vincular cor"}
        </button>}
        {canSimulate && <button className={button} aria-pressed={simulate} onClick={() => setSimulate(!simulate)}>
          {simulate ? "Desfazer simulação" : "Simular cor do Figma"}
        </button>}
        <button className={button} onClick={() => onAdjustColor(
          `Confira o fundo de ${component} em ${importPath} para a variante “${node?.name}”. O Figma usa ${fill.hex}${matched ? " (" + matched.name + ")" : ""}. ${selected ? "Verifique " + selected.name + " em " + selected.filePath + " no modo " + selected.mode + " (" + selected.value + ")." : ""} Use um token do Design System com a mesma cor. Preserve outras variantes e modos e valide a cor renderizada.`
        )}>Ajustar no código</button>
      </> : <span>Sem fundo sólido opaco para comparar.</span>}
      <button className="ml-auto font-medium text-accent" onClick={() => onOpenTokens(matched?.name ?? fill?.hex)}>Ver em Tokens</button>
      {canSimulate && <p className="w-full">
        Prévia simulada · {simulate ? "Cor do Figma" : hex ? "Cor do token selecionado" : "Estilo do perfil"}.
        {" "}A comparação verifica o valor do token. Confirme o uso no componente real.
      </p>}
    </section>
  );
  return { previewColor, panel };
}
