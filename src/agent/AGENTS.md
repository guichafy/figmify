# src/agent — Chat, Sessões ACP, Navegador e Prévias de Code

Concentra a experiência de colaboração com o agente nas duas áreas (**Canvas & IR** e **Code**), incluindo permissões, sessão ACP, navegador compartilhado, Fast Refresh e comparação visual.

## Mapa do módulo

- [useAgent.ts](useAgent.ts) — controlador das sessões independentes (`design` vs `code`), fila de turno único, histórico persistido por projeto/modo e continuação com resumo de contexto ao reabrir conversas.
- [AgentPanel.tsx](AgentPanel.tsx) e [ChatHistoryView.tsx](ChatHistoryView.tsx) — painel de chat compartilhado (instanciado separadamente para Canvas e Code; em Code é compartilhado entre a aba `Code` e o painel retrátil de `Tokens`), com barra compacta de **Histórico** / **Novo chat**, busca, renomeação, exclusão e atalhos de conversas recentes separados por área, além de blocos de código inline, detalhes de comparação visual (`ComparisonDetails`), miniatura de capturas salvas, cartão de propostas de tokens e gestão de skills aprendidas.
- [CodeWorkspace.tsx](CodeWorkspace.tsx) — coordena as cinco abas internas de Code (`Arquivos`, `Navegador`, `Componentes`, `Code Connect`, `Tokens`).
- [CodeBrowser.tsx](CodeBrowser.tsx) e [browser.ts](browser.ts) — controle do navegador isolado, mapeamento de ponteiro para pixels do Chrome, fila de ações, recuperação de capturas (0,5 s, 1 s, 2 s + botão manual) e modo comparação inline com o Figma. Sem uma página aberta, o cartão do servidor usa o mesmo `RunController` da barra superior (`runner`): **Rodar projeto** é a ação principal, e o texto precisa ser verdadeiro em cada fase. Cada fase tem `key` própria e deixa o foco no cartão: sem isso, o React reaproveita o botão, e um segundo Enter desfaz o primeiro. Só o Vite já em execução continua em `requestStart`.
- [PreviewModal.tsx](PreviewModal.tsx) e [visualReview.tsx](visualReview.tsx) — modal lightbox sob demanda para referência DOM/SVG do Figma (`Ver referência do Figma`), capturas salvas do Chrome e prévia HTML do simulador, além dos componentes de comparação visual (`BrowserComparison` / `ComparisonDetails`).
- [providers.ts](providers.ts) — registro puro espelhando `src-tauri/src/acp/providers.rs` (`PROVIDERS`, `resolveProvider`, `binaryMatchesProvider`, `presetConfig`, `agentDisplayName`, `canShareCodeBrowser`, `supportsLocalInventory`).
- [SessionPanel.tsx](SessionPanel.tsx) e [session.ts](session.ts) — inspeção de modelo, janela de contexto, opções anunciadas com troca inline via `acp_set_config_option` (sem `mode`), skills por categoria ou prefixo `$` e inventário local de **Devin CLI**, **Claude Code** e **Codex**.
- [PermissionActions.tsx](PermissionActions.tsx) — cartões de permissão (incluindo expansão sob demanda de comandos longos e JS de `evaluate_script`).
- [FastRefresh.tsx](FastRefresh.tsx) — banner e diálogo de aprovação de plano do Fast Refresh (com atalho para reiniciar o servidor local gerenciado).
- [DevServerControl.tsx](DevServerControl.tsx), [useDevServer.ts](useDevServer.ts) e [devServer.ts](devServer.ts) — controle estilo VS Code para iniciar, parar e reiniciar o servidor local na aba Code, diálogo de confiança na primeira execução, painel recolhível de saída e reconexão ao Vite externo. A preferência por projeto e repositório seleciona apenas um identificador recém-validado para o mesmo script aprovado, host e porta. Desconectar pausa a reconexão. `discovered` diz se o projeto aberto já foi lido: antes disso, não ter plano não significa que a pasta não tem um app. [MissingImports.tsx](MissingImports.tsx) lista na saída as importações do perfil ativo que faltam no projeto.
  O único controlador vive em `App` e atende Canvas e Code. Ele procura o servidor ao abrir o projeto, em qualquer área. A busca periódica, a reconexão e a abertura automática da saída só acontecem com **Code** visível. Cada passagem por um projeto é uma visita (`Visit`): depois de todo `await`, confira `hasLeft()` antes de alterar estado, avisar ou salvar preferência. As linhas de saída ficam em `controller.logs`, fora do estado de `App`: leia com `useSyncExternalStore` só onde a saída aparece, para que cada linha não renderize o Canvas de novo.
- [runProject.ts](runProject.ts) — fases e textos puros de **Rodar projeto**. `needsApproval` repete a regra do Rust apenas para decidir se o diálogo aparece. Todo comando do repositório passa por `visibleCommand` e é exibido com [CommandList.tsx](CommandList.tsx).
- [useRunProject.ts](useRunProject.ts) — pedido de **Rodar projeto**: ambiente, confirmação, instalação, início e abertura no **Navegador**. Só existe um pedido por vez, guardado em uma ref com a visita e o script. Depois de todo `await`, confira `dropped(item)`. Cancelar, trocar de projeto ou desmontar esvazia a ref, e um evento atrasado não abre nada. Um `stopped` só continua o pedido com `installFinished`, que o backend preenche. Não deduza o motivo da parada pelo plano, que também pode mostrar as dependências prontas depois de uma instalação cancelada. Só `run` e `view` criam um `OpenRequest`, que o `CodeBrowser` consome uma vez. Um `run` recarrega a aba já aberta, porque a página pode ter ficado sem servidor; `view` não mexe nela. Com a sessão de Code conectada ou ocupada, a aba abre isolada. Se a sessão usa outra aba, nada abre sem um clique. Uma parada pedida em qualquer lugar encerra o pedido em andamento (`stops`).
  - O mesmo hook instala uma vez, em segundo plano, as dependências do projeto que esta janela acabou de criar (`CreatedProject`). Isso não é um pedido da pessoa: não pergunta, não abre nada e cede a vez ao primeiro clique. Enquanto o agente de Code conecta ou trabalha, ela espera e recomeça quando ele fica livre. Um clique que encontra essa instalação sem resposta espera por `pendingInstall` e decide de novo, qualquer que seja a resposta.
- [RepositoryFiles.tsx](RepositoryFiles.tsx) — árvore somente leitura do repositório e atalho "Pedir ao agente".
- [turn.ts](turn.ts) — estado puro de turnos, extração de artefatos e histórico de prévias por seleção.

## Invariantes críticos

- **Compatibilidade Node strip-types:** [browser.ts](browser.ts), [devServer.ts](devServer.ts), [providers.ts](providers.ts), [runProject.ts](runProject.ts), [session.ts](session.ts) e [turn.ts](turn.ts) são importados diretamente por [tests/agent.test.mjs](../../tests/agent.test.mjs) e [tests/runProject.test.mjs](../../tests/runProject.test.mjs). Mantenha-os puros (sem JSX, sem `enum`, usando `import type` e `.ts` nos imports relativos).
- **Canvas e Code isolados:** rascunho, histórico, permissões e sessão ACP nunca se misturam entre `design` e `code`. Abrir ou fechar a aba compartilhada encerra apenas a sessão de Code, preservando o histórico visível.
- **Recuperação de captura sem efeitos colaterais (`CodeBrowser.tsx`):** retentativas automáticas (0,5 s, 1 s, 2 s) pausam quando a aba/janela fica oculta e **nunca** repetem cliques, navegação ou recarga.
- **Privacidade em permissões e sessão:** nunca renderize credenciais, variáveis de ambiente ou argumentos sensíveis; preserve ocultação/truncamento e o limite de aviso de 256 KiB nos cartões de permissão.

## Validação

```bash
pnpm test:agent
pnpm build
pnpm test:studio
```
