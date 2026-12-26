import { useEffect, useMemo, useRef, useState } from "react";
import { mergeThemeImport, type ShadcnThemeDraft, type ThemeImportStrategy } from "../lib/shadcnTheme";
import { api } from "../lib/tauri";
import type { ShadcnThemePreview, ThemeImportKind, ThemeImportResult } from "../types";

interface ImportState {
  kind: ThemeImportKind;
  text: string;
  pending?: boolean;
  error?: string;
  result?: ThemeImportResult;
}

export function useThemeImport(draft: ShadcnThemeDraft) {
  const [state, setState] = useState<ImportState>();
  const [strategy, setStrategy] = useState<ThemeImportStrategy>("merge");
  const request = useRef(0);
  useEffect(() => () => { ++request.current; }, []);

  const edit = (next?: ImportState) => {
    ++request.current;
    setState(next);
    setStrategy("merge");
  };
  const read = async (kind: ThemeImportKind) => {
    const id = ++request.current;
    const input = { kind, text: state?.text ?? "" };
    setState({ ...input, pending: true });
    try {
      const result = await api.parseShadcnThemeImport(input);
      if (id === request.current) setState({ ...input, result });
    } catch (error) {
      if (id === request.current) setState({ ...input, error: String(error) });
    }
  };
  const candidate = useMemo(() => state?.result && mergeThemeImport(draft, state.result, strategy),
    [draft, state, strategy]);
  return { state, edit, read, strategy, setStrategy, candidate };
}

const action = "rounded-md border border-line bg-panel px-2 py-1.5 font-medium text-ink hover:bg-hover disabled:opacity-50";
const fields = { style: "Estilo", accentTheme: "Destaque", baseColor: "Cor base", radius: "Raio", font: "Fonte", iconLibrary: "Ícones" } as const;

export function ThemeImport({ kind, session, incorporate, preview }: {
  kind: ThemeImportKind;
  session: ReturnType<typeof useThemeImport>;
  incorporate: (draft: ShadcnThemeDraft) => void;
  preview: ShadcnThemePreview | null;
}) {
  const { state, edit, read, strategy, setStrategy, candidate } = session;
  const result = state?.result;
  const css = kind === "css";
  const input = {
    value: state?.text ?? "",
    className: "w-full rounded-lg border border-line bg-workspace p-2 font-mono text-xs text-ink",
    "aria-invalid": Boolean(state?.error),
    "aria-describedby": state?.error ? "theme-import-error" : undefined,
    onChange: (event: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => edit({ kind, text: event.target.value }),
  };
  if (state && state.kind !== kind) return (
    <p className="text-xs text-body">Volte à aba {css ? "Presets" : "Importar tweakcn CSS"} para concluir ou cancelar a importação.</p>
  );
  const keys = Object.keys(fields) as (keyof typeof fields)[];
  return (
    <section aria-label="Importar tema" className="space-y-2 text-[11px] text-body">
      {css ? <>
        <label htmlFor="tweakcn-css-input" className="font-semibold">CSS do tema tweakcn ou shadcn</label>
        <textarea {...input} id="tweakcn-css-input" rows={6} placeholder=":root { --primary: #2563eb; }" />
        <p>Use :root, .dark, @theme ou @theme inline com cores HEX, RGB, HSL ou OKLCH. Limite de 256 KiB.</p>
      </> : <>
        <label htmlFor="shadcn-preset-text" className="font-semibold">Código, URL ou flags do shadcn/ui Create</label>
        <input {...input} id="shadcn-preset-text" placeholder="b0 ou ?style=nova&theme=blue" />
        <p>Leitura local, sem abrir endereços ou executar comandos.</p>
      </>}
      {state?.error && <p id="theme-import-error" role="alert" className="break-words text-danger">{state.error}</p>}
      <div className="flex flex-wrap gap-2">
        <button className={action} disabled={state?.pending} onClick={() => void read(kind)}>
          {state?.pending ? "Lendo…" : css ? "Ler CSS" : "Ler preset"}
        </button>
        {state && <button className={action} onClick={() => edit()}>Cancelar importação</button>}
      </div>
      {result && candidate && (
        <div className="space-y-2 rounded-lg border border-line bg-workspace p-2">
          <h3 className="font-semibold">Conferir importação</h3>
          {result.sourceVersion && <p>Configuração personalizada · {result.sourceVersion}. Usamos as paletas do kit local. Menus e cores de gráficos ficam fora da importação.</p>}
          <div className="figmify-scroll max-h-40 overflow-y-auto break-words">
            {result.radiusSource === "style" && <p>Raio · do estilo</p>}
            {keys.map((key) => result[key] && <p key={key}>{fields[key]} · {result[key]}</p>)}
            {([["Claro", result.lightCss], ["Escuro", result.darkCss]] as const).map(([mode, values]) =>
              Object.entries(values).map(([key, value]) => <p key={mode + key}>{mode} · {key} → {value}</p>))}
            {result.ignored.length > 0 && <p>Ignorados · {result.ignored.join(", ")}</p>}
            {result.incompatible.length > 0 && <p className="text-warning">Incompatíveis · {result.incompatible.join(", ")}</p>}
            {result.sourceVersion && !result.base && <p>O código não define a base de componentes. Mantemos a base local {candidate.base}.</p>}
            {result.base && result.base !== candidate.base && <p className="text-warning">
              Base incompatível ({result.base}). A base local {candidate.base} será mantida.
            </p>}
            {candidate.style === "lyra" && result.radius && result.radius !== "0rem" && <p>Lyra usa cantos retos. O raio importado valerá ao trocar de estilo.</p>}
          </div>
          <div className="flex flex-wrap gap-3">
            {(["merge", "replace"] as const).map((value) => <label key={value} className="flex items-center gap-1">
              <input type="radio" name="theme-import-strategy" checked={strategy === value} onChange={() => setStrategy(value)} />
              {value === "merge" ? "Mesclar" : "Substituir"}
            </label>)}
          </div>
          {strategy === "replace" && <div>
            <p className="font-semibold">Valores completados pelo kit</p>
            {keys.map((key) => !result[key] && !(key === "radius" && result.radiusSource) &&
              <p key={key}>{fields[key]} · {key === "radius" || key === "font" ? "do estilo" : candidate[key]}</p>)}
            <p>Sombras da biblioteca. Os ajustes anteriores serão descartados.</p>
            {preview && <details className="mt-1">
              <summary className="cursor-pointer">Cores completadas</summary>
              <div className="figmify-scroll max-h-32 overflow-y-auto break-words">
                {([["Claro", preview.lightCss ?? preview.lightTokens, result.lightCss],
                  ["Escuro", preview.darkCss ?? preview.darkTokens, result.darkCss]] as const).map(([mode, colors, imported]) =>
                  Object.entries(colors).map(([key, value]) => !imported[key] &&
                    <p key={mode + key}>{mode} · {key} → {value}</p>))}
              </div>
            </details>}
          </div>}
          <button disabled={!preview} className={action} onClick={() => { incorporate(candidate); edit(); }}>Incorporar</button>
        </div>
      )}
    </section>
  );
}
