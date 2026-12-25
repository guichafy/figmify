import { useEffect, useState } from "react";
import { ExternalLink, Plug } from "lucide-react";
import { isDevinCloud, isDevinSandbox, supportsLocalInventory } from "../agent/providers";
import type { AgentController } from "../agent/useAgent";
import { api } from "../lib/tauri";
import type { AcpHarnessConfig, AgentInventory, DesignToolkit, ToolkitSkill } from "../types";
import { button, primary, useAction } from "./ShadcnRegistries";

const installed = { yes: "Instalada no projeto", partial: "Instalada para parte dos agentes", no: "Não instalada" };

interface Props {
  profile: string;
  hasRepo: boolean;
  config: AcpHarnessConfig;
  agent: AgentController;
  busy: boolean;
}

/** Skills and MCP servers of the active Design System. The parent remounts it for another profile. */
export function AgentToolkit({ profile, hasRepo, config, agent, busy }: Props) {
  const [toolkit, setToolkit] = useState<DesignToolkit>();
  const [confirming, setConfirming] = useState<string>();
  const [skipped, setSkipped] = useState<string[]>([]);
  const [draft, setDraft] = useState<{ skills: string[]; servers: string[] }>();
  const [inventory, setInventory] = useState<{ id: string; data: AgentInventory }>();
  const { pending, run, message } = useAction();
  const { session } = agent;
  const disabled = busy || !!pending || !hasRepo;
  const local = !config.useMockAgent && !isDevinCloud(config) && !isDevinSandbox(config);
  const resources = inventory && inventory.id === session.sessionId ? inventory.data : null;
  const skills = toolkit?.skills.filter((skill) => skill.active) ?? [];
  const servers = toolkit?.servers.filter((server) => server.active) ?? [];
  // The session keeps a server after the profile stops using it.
  const listed = toolkit?.servers.filter((server) => server.active || session.designMcps.includes(server.id)) ?? [];
  const wanted = servers.filter((server) => !skipped.includes(server.id));

  useEffect(() => {
    void run("load", async () => setToolkit(await api.getDesignToolkit()));
  }, []);

  const link = (label: string, url: string) => (
    <button type="button" className="inline-flex items-center gap-1 text-accent hover:underline"
      onClick={() => void run("open", () => api.openExternalPage(url))}>
      {label}<ExternalLink className="size-3" aria-hidden="true" />
    </button>
  );

  const save = (choice: { skills: string[]; servers: string[] } | null) => run("save", async () => {
    setToolkit(await api.setDesignToolkit(choice));
    setDraft(undefined);
    return "Conjunto salvo. Ele vale para os próximos pedidos em Code.";
  });

  const toggle = (kind: "skills" | "servers", id: string, on: boolean) => setDraft((current) => current && ({
    ...current, [kind]: on ? [...current[kind], id] : current[kind].filter((item) => item !== id),
  }));

  const confirmation = (skill: ToolkitSkill) => (
    <div role="group" aria-label={`Confirmar ${skill.id}`} className="space-y-2 rounded-lg border border-line bg-workspace p-3">
      <p>O npx baixa <code>{toolkit?.installer}</code> e a skill de <code>{skill.source}</code>, no commit <code>{skill.commit.slice(0, 7)}</code>.
        {" "}O Figmify confere o conteúdo e copia para <code>.agents/skills</code> e <code>.claude/skills</code> do projeto. Pastas existentes não são alteradas.</p>
      <p>Uma skill orienta o agente e pode pedir que ele execute comandos.</p>
      <div className="flex flex-wrap items-center gap-2">
        <button className={primary} disabled={disabled} onClick={() => void run(skill.id, async () => {
          setToolkit(await api.installDesignSkill(skill.id));
          setConfirming(undefined);
          return `Skill ${skill.id} instalada. Reconecte o agente para usá-la.`;
        })}>{pending === skill.id ? "Instalando…" : "Instalar skill"}</button>
        <button className={button} disabled={!!pending} onClick={() => setConfirming(undefined)}>Cancelar</button>
        {link("Ver auditoria", skill.audit)}
      </div>
    </div>
  );

  return (
    <div className="figmify-scroll min-h-0 flex-1 overflow-y-auto text-xs text-body">
      <div className="mx-auto flex max-w-3xl flex-col gap-5 p-5 leading-relaxed">
        {message}
        <div>
          <h2 className="text-base font-semibold text-ink">Skills e MCPs · {profile}</h2>
          <p>O que os agentes de Code usam com este Design System. Cada perfil tem o seu conjunto.</p>
        </div>

        <section aria-label="Skills" className="space-y-3 border-t border-line pt-4">
          <h2 className="text-sm font-semibold text-ink">Skills</h2>
          {toolkit && !skills.length && <p>Nenhuma skill neste perfil.</p>}
          {!hasRepo && <p>Selecione o repositório do projeto para instalar skills.</p>}
          {skills.map((skill) => (
            <article key={skill.id} aria-label={skill.id} className="space-y-2">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <h3 className="font-mono font-semibold text-ink">{skill.id}</h3>
                <span className="flex items-center gap-3">
                  <span className={skill.installed === "yes" ? "text-success" : "text-muted"}>{installed[skill.installed]}</span>
                  {skill.installed !== "yes" && confirming !== skill.id && (
                    <button className={button} disabled={disabled} onClick={() => setConfirming(skill.id)}>Instalar</button>
                  )}
                </span>
              </div>
              <p>{skill.summary} {link("Documentação", skill.docs)}</p>
              {skill.warning && <p className="text-danger">{skill.warning}</p>}
              {confirming === skill.id && confirmation(skill)}
            </article>
          ))}
        </section>

        <section aria-label="MCPs" className="space-y-3 border-t border-line pt-4">
          <h2 className="text-sm font-semibold text-ink">MCPs</h2>
          {toolkit && !servers.length && <p>Nenhum MCP neste perfil.</p>}
          {listed.map((server) => {
            const sent = session.designMcps.includes(server.id);
            return (
              <article key={server.id} aria-label={server.id} className="space-y-1">
                <label className="flex items-center gap-2">
                  <input type="checkbox" disabled={disabled || sent} checked={sent || !skipped.includes(server.id)}
                    onChange={(e) => setSkipped((ids) => e.target.checked ? ids.filter((id) => id !== server.id) : [...ids, server.id])} />
                  <span className="font-mono font-semibold text-ink">{server.id}</span>
                  <code>{server.package}</code>
                  {sent && <span role="status" className="text-success">Enviado à sessão</span>}
                </label>
                <p>{server.summary} {link("Documentação", server.docs)}</p>
                {server.warning && <p className="text-danger">{server.warning}</p>}
                {!server.active && <p>Fora do conjunto do perfil. Desconecte o agente para retirá-lo da sessão.</p>}
              </article>
            );
          })}
          {listed.length > 0 && (!hasRepo ? <p>Selecione o repositório do projeto.</p> : !local ? (
            <p>Disponível com um agente local, fora do simulador e dos modos cloud e sandbox do Devin.</p>
          ) : session.designMcps.length ? (
            <button className={button} disabled={disabled} onClick={agent.toggleConnection}>Desconectar agente</button>
          ) : (
            <>
              <p>Ao conectar, você autoriza o npx a baixar e executar os pacotes marcados nesta sessão de Code. A autorização termina com a sessão.
                {session.connected && " Reconectar inicia uma nova sessão e mantém o chat visível."}</p>
              <button className={button} disabled={disabled || !wanted.length}
                onClick={() => void agent.connectWith(wanted.map((server) => server.package))}>
                <Plug className="size-3.5" />{session.connected ? "Reconectar com MCPs" : "Conectar com MCPs"}
              </button>
            </>
          ))}
          {session.connected && session.sessionId && supportsLocalInventory(config) && (
            <div className="flex flex-wrap items-center gap-2">
              <button className={button} disabled={disabled} onClick={() => void run("inventory", async () => {
                const id = session.sessionId;
                if (id) setInventory({ id, data: await api.acpInventory(id) });
              })}>Verificar no agente</button>
              {resources && (
                <p role="status">
                  {[
                    ...skills.map(({ id }) => `Skill ${id}: ${!resources.skills ? "sem informação" : resources.skills.some((s) => s.name.toLowerCase() === id) ? "encontrada" : "não listada"}`),
                    ...servers.map(({ id }) => {
                      const own = resources.servers?.find((s) => s.name.toLowerCase() === id);
                      return `MCP ${id} no agente: ${!resources.servers ? "sem informação" : !own ? "não configurado" : own.enabled === false ? "desativado" : "configurado"}`;
                    }),
                  ].join(" · ")}
                </p>
              )}
            </div>
          )}
        </section>

        {toolkit && (
          <section aria-label="Conjunto do perfil" className="space-y-3 border-t border-line pt-4">
            <h2 className="text-sm font-semibold text-ink">Conjunto do perfil</h2>
            <p>{toolkit.customized ? "Personalizado neste projeto." : "Padrão da arquitetura do Design System."}</p>
            {draft ? (
              <>
                {(["skills", "servers"] as const).map((kind) => (
                  <fieldset key={kind} className="space-y-1.5">
                    <legend className="font-medium text-ink">{kind === "skills" ? "Skills" : "MCPs"}</legend>
                    {toolkit[kind].map(({ id, summary }) => (
                      <label key={id} className="flex items-start gap-2">
                        <input type="checkbox" className="mt-0.5" checked={draft[kind].includes(id)}
                          onChange={(e) => toggle(kind, id, e.target.checked)} />
                        <span><span className="font-mono text-ink">{id}</span> · {summary}</span>
                      </label>
                    ))}
                  </fieldset>
                ))}
                <div className="flex flex-wrap gap-2">
                  <button className={primary} disabled={busy || !!pending} onClick={() => void save(draft)}>Salvar conjunto</button>
                  <button className={button} disabled={!!pending} onClick={() => setDraft(undefined)}>Cancelar</button>
                </div>
              </>
            ) : (
              <div className="flex flex-wrap gap-2">
                <button className={button} disabled={busy || !!pending} onClick={() => setDraft({
                  skills: skills.map(({ id }) => id), servers: servers.map(({ id }) => id),
                })}>Personalizar conjunto</button>
                {toolkit.customized && (
                  <button className={button} disabled={busy || !!pending} onClick={() => void save(null)}>Voltar ao padrão</button>
                )}
              </div>
            )}
          </section>
        )}
      </div>
    </div>
  );
}
