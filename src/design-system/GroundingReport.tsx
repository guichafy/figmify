import type { DesignGrounding, TokenMatch } from "../types";

export function TokenMatches({ items }: { items: TokenMatch[] }) {
  return (
    <details className="mt-2">
      <summary className="cursor-pointer font-medium text-body">Escalas e tokens ({items.length})</summary>
      <ul className="mt-1 max-h-40 space-y-1 overflow-auto">
        {items.map((item, index) => (
          <li key={index}>
            {item.name} → {item.target ?? "Sem correspondência"}
            {item.status === "framework-builtin" && " · Nativo do Tailwind"}
            {item.ambiguousWith.length > 0 && ` · Alternativas: ${item.ambiguousWith.join(", ")}`}
            {item.ambiguousFrom.length > 0 && ` · Declarado em ${item.ambiguousFrom.join(", ")}`}
          </li>
        ))}
      </ul>
    </details>
  );
}

export function GroundingReport({ report }: { report: DesignGrounding }) {
  return (
    <details open className="border-b border-line bg-panel px-5 py-3 text-xs text-body">
      <summary className="cursor-pointer font-semibold text-ink">Correspondências no projeto</summary>
      <ul className="mt-2 max-h-44 space-y-2 overflow-auto break-words">
        {report.components.map((row, index) => (
          <li key={index}>
            <strong>{row.name}</strong> → {row.match?.importPath ?? "Sem correspondência"}
            {row.staleOverride && <div className="text-warning">O vínculo salvo aponta para um componente ausente.</div>}
            {row.matchedProps.length > 0 && <div>Props compatíveis · {row.matchedProps.join(", ")}</div>}
            {row.unmatchedProps.length > 0 && <div className="text-warning">Props ausentes · {row.unmatchedProps.join(", ")}</div>}
            {row.ambiguousWith.length > 0 && <div>Verifique também · {row.ambiguousWith.map((item) => item.importPath).join(", ")}</div>}
          </li>
        ))}
      </ul>
      <TokenMatches items={report.tokens} />
      <details className="mt-2">
        <summary className="cursor-pointer font-medium">Ícones ({report.icons.length})</summary>
        <ul className="mt-1 max-h-40 space-y-1 overflow-auto">
          {report.icons.map((icon) => (
            <li key={icon.name}>{icon.name} → {icon.matches.map((item) =>
              `${item.source} ${item.export ?? ""} · ${item.color} · ${item.import === "url" ? "URL (img não herda a cor)" : "componente (use color)"}`
            ).join(" / ") || "Sem correspondência"}</li>
          ))}
        </ul>
      </details>
    </details>
  );
}
