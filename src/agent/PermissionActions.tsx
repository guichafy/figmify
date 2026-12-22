import { useState } from "react";
import type { AcpUiEvent, PermissionOption } from "../types";

export function PermissionActions({ permission, respond }: {
  permission: Extract<AcpUiEvent, { eventType: "permission_request" }>;
  respond: (optionId: string | null) => Promise<void>;
}) {
  const [pending, setPending] = useState(false);
  const { options } = permission;
  const inputs = [
    { label: "Comando completo", summary: "Ver comando completo", text: permission.full_command },
    { label: "Função JavaScript completa", summary: "Ver função JavaScript completa", text: permission.full_function },
  ];
  const once = options.filter((o) => o.kind.endsWith("_once"));
  const other = options.filter((o) => !o.kind.endsWith("_once"));
  const choose = async (id: string | null) => {
    if (pending) return;
    setPending(true);
    try {
      await respond(id);
    } finally {
      setPending(false);
    }
  };
  const action = (option: PermissionOption) => (
    <button
      key={option.optionId}
      disabled={pending}
      data-permission={option.kind}
      className={option.kind === "allow_once" ? "primary" : "text-left"}
      onClick={() => void choose(option.optionId)}
    >
      {option.kind === "allow_once" && /^allow( once)?$/i.test(option.name)
        ? "Permitir uma vez"
        : option.kind === "reject_once" && /^(reject|deny)( once)?$/i.test(option.name)
          ? "Recusar"
          : option.name}
    </button>
  );

  return (
    <div className="mt-2 flex flex-wrap gap-1">
      {inputs.map(({ label, summary, text }) => text && (
        <details key={label} className="min-w-0 w-full text-xs text-body">
          <summary className="py-1 font-medium">{summary}</summary>
          <pre
            role="region"
            aria-label={label}
            tabIndex={0}
            className="figmify-scroll my-1 max-h-48 overflow-auto rounded-md border border-line bg-panel p-2 whitespace-pre-wrap wrap-anywhere select-text"
          >{text}</pre>
        </details>
      ))}
      {once.map(action)}
      {!options.some((o) => o.kind === "reject_once") && (
        <button disabled={pending} onClick={() => void choose(null)}>Recusar</button>
      )}
      {other.length > 0 && (
        <details className="w-full text-body">
          <summary className="py-1 text-xs">Outras opções de permissão</summary>
          <div className="flex flex-col items-start gap-1">{other.map(action)}</div>
        </details>
      )}
    </div>
  );
}
