# src/agent — Chat, Sessões ACP, Navegador e Prévias de Code

Concentra a experiência de colaboração com o agente nas duas áreas (**Canvas & IR** e **Code**), incluindo permissões, sessão ACP, navegador compartilhado, Fast Refresh e comparação visual.

## Mapa do módulo

- [useAgent.ts](useAgent.ts) — controlador das sessões independentes (`design` vs `code`), fila de turno único e stream de eventos.
- [AgentPanel.tsx](AgentPanel.tsx) — painel de chat compartilhado (instanciado separadamente para Canvas e Code) e gestão de skills aprendidas.
- [CodeWorkspace.tsx](CodeWorkspace.tsx) — coordena abas de Code (`Figma e prévias`, `Navegador`, `Arquivos`, `Code Connect`, `Storybook`, `Tokens`).
- [CodeBrowser.tsx](CodeBrowser.tsx) e [browser.ts](browser.ts) — controle do navegador isolado, mapeamento de ponteiro para pixels do Chrome, fila de ações, recuperação de capturas (0,5 s, 1 s, 2 s + botão manual) e modo comparação inline com o Figma.
- [AgentPreview.tsx](AgentPreview.tsx) e [visualReview.tsx](visualReview.tsx) — referência DOM/SVG do Canvas, prévias/versões do agente, blocos de código, componente de comparação visual (`BrowserComparison` / `ComparisonDetails`) e registro de feedback visual.
- [SessionPanel.tsx](SessionPanel.tsx) e [session.ts](session.ts) — inspeção de modelo, janela de contexto, opções anunciadas e inventário local do Devin CLI.
- [PermissionActions.tsx](PermissionActions.tsx) — cartões de permissão (incluindo expansão sob demanda de comandos longos e JS de `evaluate_script`).
- [FastRefresh.tsx](FastRefresh.tsx) — banner e diálogo de aprovação de plano do Fast Refresh (com atalho para reiniciar o servidor local gerenciado).
- [DevServerControl.tsx](DevServerControl.tsx), [useDevServer.ts](useDevServer.ts) e [devServer.ts](devServer.ts) — controle estilo VS Code para iniciar, parar e reiniciar o servidor local na aba Code, diálogo de confiança na primeira execução e painel recolhível de saída.
- [RepositoryFiles.tsx](RepositoryFiles.tsx) — árvore somente leitura do repositório e atalho "Pedir ao agente".
- [turn.ts](turn.ts) — estado puro de turnos, extração de artefatos e histórico de prévias por seleção.

## Invariantes críticos

- **Compatibilidade Node strip-types:** [browser.ts](browser.ts), [devServer.ts](devServer.ts), [session.ts](session.ts) e [turn.ts](turn.ts) são importados diretamente por [tests/agent.test.mjs](../../tests/agent.test.mjs). Mantenha-os puros (sem JSX, sem `enum`, usando `import type` e `.ts` nos imports relativos).
- **Canvas e Code isolados:** rascunho, histórico, permissões e sessão ACP nunca se misturam entre `design` e `code`. Abrir ou fechar a aba compartilhada encerra apenas a sessão de Code, preservando o histórico visível.
- **Recuperação de captura sem efeitos colaterais (`CodeBrowser.tsx`):** retentativas automáticas (0,5 s, 1 s, 2 s) pausam quando a aba/janela fica oculta e **nunca** repetem cliques, navegação ou recarga.
- **Privacidade em permissões e sessão:** nunca renderize credenciais, variáveis de ambiente ou argumentos sensíveis; preserve ocultação/truncamento e o limite de aviso de 256 KiB nos cartões de permissão.

## Validação

```bash
pnpm test:agent
pnpm build
pnpm test:studio
```
