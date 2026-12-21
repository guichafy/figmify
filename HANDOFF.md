# Vibe Web — handoff para Claude Code

**21 de dezembro de 2026 · macOS · Tauri 2, Rust, React 19, TypeScript e Vite**

## Comece aqui

Abra a pasta de trabalho `~/Workspaces/FigmaProject` na máquina do usuário. A última tarefa foi **corrigir a consulta prematura ao histórico do Chrome na abertura da prévia**. A correção está implementada e testada. Não há uma nova funcionalidade aprovada neste handoff.

**Continue na `main` local.** O commit que adiciona este handoff também inclui as implementações, os testes e a documentação. A revisão anterior era `ddf2871`. Para localizar o commit, use `git log -1 --diff-filter=A --oneline -- HANDOFF.md`. Confira `git status --short --branch -uall` e preserve eventuais mudanças posteriores. As cópias em `.worktrees/` estão em outras revisões. As evidências locais descritas ao fim deste arquivo ficam fora do Git.

Responda em português quando o usuário escrever em português. Se ele escrever em inglês, faça a correção breve solicitada e responda em inglês. Quando houver uma inconsistência que exija escolher um comportamento do produto, apresente alternativas, consequências e uma recomendação para o usuário decidir.

## Última correção e investigação em aberto

Em [browser.rs](src-tauri/src/browser.rs), `Browser::open` navega e [open_code_browser](src-tauri/src/code_browser.rs) solicita a primeira imagem antes de conectar o MCP. No registro original, `Page.getNavigationHistory` saiu 80 µs após `Page.frameNavigated`. O registro guardava o ID do erro. Ao alternar entre `127.0.0.1` e `localhost` no mesmo servidor de teste, foi possível obter a mensagem do CDP `-32000 Not attached to an active page`.

- O renderizador pode anunciar o documento antes de o Chrome ativá-lo para o histórico. `PageLoad` acompanha os eventos da página principal. `navigation_history()` aguarda a ativação por `Target.targetInfoChanged` ou o fim da carga por `Page.frameStoppedLoading`.
- A ordem dos eventos pode se inverter. O código confere a URL efetiva após redirecionamentos, desconta o fragmento e ignora notificações de outras abas e metadados do endereço anterior. A captura antiga é invalidada imediatamente. A espera usa um receptor clonado para preservar a detecção de mudanças em `loaded_capture`.
- Mantenha a leitura separada das ações. Uma captura descartada pode ser refeita sem repetir clique, navegação ou recarga. Preserve a validação de URL local, portas reservadas e limite de 8.192 bytes.
- [Testes de regressão](src-tauri/src/browser/tests.rs) incluem `history_waits_for_the_main_page_to_become_active_without_reloading` e `chrome_first_capture_after_local_redirect_needs_no_retry_or_reload`. Este último chama `capture(false)` diretamente para que as retentativas da interface não escondam uma falha.

**Ponto em aberto, se o usuário quiser continuar a investigação.** Uma execução intermediária informou conexão encerrada na 32ª navegação. A causa continua desconhecida. Três séries seguintes de 160 navegações passaram. A mensagem genérica, por si só, não prova que o processo do Chrome caiu. Se voltar a ocorrer, separe falha de transporte, encerramento do processo e resposta CDP incompleta. Registre método, ID, evento e tempo relativo em um teste isolado, sem URLs privadas ou dados de sessão. Não adicione recarga automática para contornar o problema.

## Decisões de produto que devem ser preservadas

| Área | Comportamento combinado |
| --- | --- |
| Canvas & IR → Code | O chat do Canvas cria e edita o desenho local. **Implementar** prepara o pedido de Code com seleção e Design System. Cada área mantém rascunho, histórico, permissões e sessão ACP próprios. Um pedido por vez. A geometria segue o arquivo `.fig`. |
| Code Connect | Fica dentro de Code. Usar componentes reais, conferir imports, props e variantes. O catálogo Banco Laranja foi removido. Perfis de projeto ficam em `.figforge/design-systems.json`. O caso de teste usa Material UI. |
| Navegador | Chrome isolado em perfil temporário. A pessoa e o Chrome DevTools MCP usam a mesma aba. Compartilhar vem marcado para agentes locais e pode ser desmarcado antes de abrir. Abrir ou fechar a aba compartilhada encerra a sessão ACP de Code. O histórico visível fica, e a próxima sessão começa sem o contexto anterior. |
| Permissões | Modos Manual, Edit, Smart e Bypass. Em Manual, permitir revisão integral sob demanda de comandos longos e da função JavaScript de `evaluate_script`, com aprovação individual. |
| Fast Refresh | Detectar React com Vite sem plugin. Mostrar arquivos e comando antes de aplicar. Para testar continuidade, configurar antes de iniciar o servidor. Após editar, o Devin deve aguardar a atualização e confirmar o efeito no DOM via MCP. Se não conseguir, suspender correções e pedir autorização antes de recarregar. Essa regra está nas instruções do agente. |
| Prévia salva | Em Code compartilhado, comparar o conteúdo dos arquivos no início e fim do pedido. Exigir mudança real e edição registrada pelo ACP ou mudança visual. Isso cobre edições pelo terminal e descarta alterações revertidas. O PNG em `.figforge/preview-<id>.png` conserva a posição da aba. Movimento isolado não gera versão. |
| Recuperação | Manter a imagem anterior, tentar atualizar após 0,5 s, 1 s e 2 s e oferecer **Tentar novamente**. Preservar a sessão e o estado encontrado. A rolagem após uma recarga solicitada fica a cargo do Chrome. |
| Comparação | Reutilizar a referência DOM/SVG do Canvas enquanto seleção, dimensões e conteúdo forem os mesmos. Medir o site de novo na origem, estabilizar animações e restaurar a aba. Se duas capturas separadas por pelo menos 100 ms diferirem, suspender a medição, avisar o Devin e manter a prévia funcionando. |

## Onde mexer

- [CodeWorkspace](src/agent/CodeWorkspace.tsx), [CodeBrowser](src/agent/CodeBrowser.tsx) e [FastRefresh](src/agent/FastRefresh.tsx) organizam a experiência em Code. [useAgent](src/agent/useAgent.ts), [turn](src/agent/turn.ts) e [PermissionActions](src/agent/PermissionActions.tsx) tratam sessões, pedidos e permissões.
- [browser.rs](src-tauri/src/browser.rs) controla o Chrome e o CDP. [code_browser.rs](src-tauri/src/code_browser.rs) coordena a aba compartilhada, o MCP e o fim do pedido. [agent_turn.rs](src-tauri/src/agent_turn.rs) trata a prévia. [fast_refresh](src-tauri/src/fast_refresh/) analisa e configura o Vite.
- [comparison.rs](src-tauri/src/browser/comparison.rs) e [comparison.js](src-tauri/src/browser/comparison.js) estabilizam e restauram a página. [visual_review.rs](src-tauri/src/visual_review.rs) gerencia a referência e as medições. [visual_diff.rs](src-tauri/src/visual_diff.rs) calcula as diferenças. A ponte do Vibe Web oferece `compare_preview_to_figma`. O Chrome DevTools MCP inspeciona a aba.
- O [README](README.md) detalha o fluxo do produto, os limites e os comandos de desenvolvimento.

## Executar e validar

Na raiz, use Node 24, pnpm, Rust estável e os pré-requisitos do Tauri. Para testes reais, use Chrome instalado e portas locais disponíveis. Instale dependências com `pnpm install --frozen-lockfile` quando necessário. Inicie o aplicativo com `pnpm tauri:dev`.

```sh
pnpm test
pnpm test:rust
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --ignored
pnpm test:browser
```

A última rodada passou em **238 testes** somando 43 de frontend, 183 de Rust, 4 da ponte local e 8 com Chrome. Os testes extras temporários passaram em 24 aberturas React e 160 navegações com captura direta. As sondas foram removidas. O MCP real foi testado separadamente. A rodada do histórico não acionou o Devin. Os dois arquivos Rust editados passaram no `rustfmt`. O `cargo fmt --check` global apontou diferenças preexistentes em outros arquivos.

Para Fast Refresh, `pnpm test:fast-refresh` cria projetos descartáveis com npm e pnpm e precisa do registro de pacotes e do Chromium do Playwright. `pnpm test:studio` usa IPC simulado. Para conferir apenas a conexão e o inventário do Devin CLI autenticado, use `cargo test --locked --manifest-path src-tauri/Cargo.toml --test devin_acp devin_local_handshake_and_inventory -- --ignored`.

## Repetir o teste completo com Devin, quando solicitado

As evidências ficam neste Mac, fora do Git. O diretório pai de `Fast-Refresh-Devin` contém `Historico-Chrome.json`. Dentro da pasta estão `Comparacao.html`, `Medicoes.json`, os PNGs, dois patches e o ZIP do projeto **já corrigido**. Para recuperar a base com a diferença inicial e sem Fast Refresh, execute o bloco em um terminal separado. O procedimento foi verificado em uma pasta temporária nova.

```sh
set -e
evidencias="$HOME/.codex/visualizations/2026/12/21/01a296f4-bcf1-7a00-af77-07fda72e669c/Fast-Refresh-Devin"
destino=$(mktemp -d)
unzip -q "$evidencias/Conta-Digital.zip" -d "$destino"
cd "$destino/ContaDigital"
git apply --reverse "$evidencias/Devin.patch"
git apply --reverse "$evidencias/Fast-Refresh.patch"
pwd
pnpm install --frozen-lockfile
```

1. Abra no Vibe Web a pasta `ContaDigital` impressa por `pwd`. Selecione **Home / Conta Digital** em 390 × 844 no Canvas, com o perfil **Conta · Material UI**, e clique em **Implementar**.
2. Em **Code → Arquivos**, aplique **Configurar Fast Refresh**. No caso validado, o app instalou `@vitejs/plugin-react@4.7.0` para Vite 6.4.6, criou `vite.config.mjs` e atualizou `package.json` e `pnpm-lock.yaml`. Inicie `pnpm dev` na cópia e use a URL local informada pelo Vite.
3. Use Devin local autenticado em Manual, com o MCP do Vibe Web e o compartilhamento do Chrome ativos. Role até 396 px. Confira `performance.timeOrigin`, `scrollY` e os nomes, estados, inícios e tempos correntes de `document.getAnimations()` antes e depois. Mantenha a seleção anexada.
4. Em **Inspecionar e corrigir**, peça ao Devin para diagnosticar sozinho, buscar `above16 = 0`, confirmar o DOM na mesma aba e obter duas leituras consecutivas com `compare_preview_to_figma`. Não entregue a solução abaixo. O objetivo de zero é específico do teste. O padrão do produto permite parar em até 0,2% sem problemas relevantes e aceita até seis chamadas por pedido.

**Resultado histórico para conferir.** O Devin real mediu 20 → 0 → 0 pixels acima do limite entre 329.160. Manteve o documento, 396 px de rolagem e o início das animações `brilho`, `pulso` e `flutuar`. Gerou `public/avatar-38.png` a partir do original e alterou `src/App.tsx` na cópia de teste. O desvio máximo caiu de 24 para 11. Zero significa que nenhum pixel ultrapassou 16 em qualquer canal RGB. Ainda restavam 2.080 pixels com diferenças menores de cor. O resultado pode variar com fontes e versão do Chrome.
