# Documentação do Figmify

Índice da documentação técnica, decisões de produto e histórico do repositório.

## Referências ativas

- [README.md](../README.md) — visão geral compacta do produto, fluxo principal e comandos essenciais.
- [guia-de-uso.md](guia-de-uso.md) — comportamento detalhado de projetos, templates, Canvas & IR, protótipos, copiar/colar com o Figma, Design Systems, Code Connect e Componentes.
- [code-e-agente.md](code-e-agente.md) — fluxo em Code, navegador Chrome compartilhado, Fast Refresh, comparação visual 1×, skills, sessão ACP, agentes multi-provedor (**Devin CLI**, **Claude Code**, **Codex**), permissões e limites.
- [Contexto compacto](contexto-compacto.md), [correspondências no projeto](correspondencias-do-projeto.md) e [comparação de alterações](comparar-alteracoes.md) — implementação de telas e atualizações por frame.
- [Temas e fórmulas](temas-e-formulas.md) — importação de CSS, contraste e variáveis calculadas.
- [Comandos e diagnóstico](comandos-e-diagnostico.md) — atalhos, provedores e pedidos em etapas.
- [Grid e protótipos](grid-e-prototipos.md) — trilhas, controles interativos e ações condicionais.
- [cli-e-mcp.md](cli-e-mcp.md) — inspeção, auditoria e exportação de arquivos locais sem janela, acesso externo e histórico MCP.
- [Da prévia local ao Canvas](codigo-para-canvas.md) — captura editável e sincronização por MCP no chat de Design.
- [Inspeção e diagnósticos do Chrome](inspecao-e-diagnosticos.md) — seletor de elementos, congelamento e resumo de erros.
- [Pontos de restauração, worktrees e prévias](iteracao-em-code.md) — reversão por pedido, experimentos isolados e grade responsiva.
- [testes-e-qualidade.md](testes-e-qualidade.md) — suítes automatizadas, manutenção de fixtures/snapshots, Semgrep e testes de compatibilidade local.
- [Fontes locais e quebras de linha](fontes-locais.md) — substituições, métricas do texto e glifos do arquivo.
- [Desempenho do Canvas](desempenho-canvas.md) — histórico compartilhado, atualizações incrementais e medições com 10 mil camadas.
- [AGENTS.md](../AGENTS.md) — índice do harness de engenharia, regras globais, mapa de `AGENTS.md` por módulo e catálogo de skills em `.agents/skills/`.
- [product-decisions.md](product-decisions.md) — decisões permanentes de produto e invariantes comportamentais que devem ser preservadas em evoluções futuras.
- [storybook-workbench-preview.md](storybook-workbench-preview.md) — memória do projeto sobre a separação Design System vs. componentes do app e a adoção da prévia real via Vite no Workbench.
- [analise-tecnica-2026-12-21.md](analise-tecnica-2026-12-21.md) — análise técnica de dívidas, riscos e lacunas de teste priorizadas.

## Especificações e planos

- [Tema shadcn/ui com escolha guiada e personalização avançada](superpowers/specs/2026-12-26-tema-shadcn-design.md) e [plano de implementação](superpowers/plans/2026-12-26-tema-shadcn.md) — decisões e validação da prévia, escolha e personalização de temas, favoritos e componentes reais.
- [RFC de colaboração P2P](colaboracao-p2p.md) — proposta de sincronização de operações entre editores.

- [Seleção de contexto no chat do agente](superpowers/specs/2026-12-25-selecao-contexto-agente-design.md) — busca e navegação por categorias na `Biblioteca.ds.fig` e nos demais arquivos abertos.
- [superpowers/specs/2026-12-25-catalogo-registries-design.md](superpowers/specs/2026-12-25-catalogo-registries-design.md) — especificação, já implementada, do foco em shadcn/ui, navegação de registries e apps em Base UI.
- [superpowers/plans/2026-12-25-catalogo-registries.md](superpowers/plans/2026-12-25-catalogo-registries.md) — plano de implementação do catálogo de registries e app em Base UI.
- [superpowers/specs/2026-12-25-shadcn-figma-design-system-design.md](superpowers/specs/2026-12-25-shadcn-figma-design-system-design.md) — especificação, já implementada, da biblioteca nativa shadcn/ui em `.fig`, modos multi-coleção, propriedades de componente e temas.
- [superpowers/plans/2026-12-25-shadcn-figma-design-system.md](superpowers/plans/2026-12-25-shadcn-figma-design-system.md) — plano de implementação da biblioteca nativa shadcn/ui e ferramentas MCP.
- [superpowers/specs/2026-12-25-shadcn-cli-skills-mcp-design.md](superpowers/specs/2026-12-25-shadcn-cli-skills-mcp-design.md) — especificação, já implementada, da CLI do shadcn, das skills e dos MCPs por Design System.
- [superpowers/specs/2026-12-24-criar-e-rodar-projeto-design.md](superpowers/specs/2026-12-24-criar-e-rodar-projeto-design.md) — especificação, já implementada, para criar projetos web executáveis e rodá-los com um clique, com o que ficou pendente.
- [superpowers/specs/2026-12-21-prototipo-fase-2-design.md](superpowers/specs/2026-12-21-prototipo-fase-2-design.md) — especificação da fase 2 de protótipos interativos.
- [superpowers/specs/2026-12-21-prototipo-fase-3-design.md](superpowers/specs/2026-12-21-prototipo-fase-3-design.md) — especificação da fase 3 de protótipos interativos.
- [superpowers/plans/2026-12-24-criar-e-rodar-projeto.md](superpowers/plans/2026-12-24-criar-e-rodar-projeto.md) — plano de implementação para criar e rodar projetos web.
- [superpowers/plans/2026-12-21-prototipo-componentes-interativos.md](superpowers/plans/2026-12-21-prototipo-componentes-interativos.md) — plano de implementação de componentes interativos no protótipo.
- [superpowers/specs/2026-12-24-multi-agent-acp-design.md](superpowers/specs/2026-12-24-multi-agent-acp-design.md) — especificação da integração ACP multi-agente (Devin CLI, Claude Code e Codex).
- [superpowers/plans/2026-12-24-multi-agent-acp.md](superpowers/plans/2026-12-24-multi-agent-acp.md) — plano de implementação da integração ACP multi-agente.

## Arquivo histórico

- [archive/handoff-2026-12-21.md](archive/handoff-2026-12-21.md) — snapshot histórico de handoff (21/12/2026), mantido apenas para contexto de investigações anteriores (ex.: diagnóstico do histórico CDP no Chrome).
