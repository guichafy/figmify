# Análise técnica: code smells, design e lacunas de teste

**Base analisada:** commit `0fd8498`, em uma cópia isolada, revalidada no `8ea4ae1` (rename para Figmify). As linhas citadas valem nos dois.
**Data:** 21 de dezembro de 2026. Nenhum código do projeto foi alterado por esta análise.

## Linha de base

| Verificação (no commit `0fd8498`) | Resultado |
| --- | --- |
| `tsc` e `vite build` | passam |
| `pnpm test` (68) | passa |
| Testes de interface do studio (86) | passam |
| `cargo test` (239 + 3) | passa |
| `cargo test --lib -- --ignored` (4) | passa |
| `cargo clippy --all-targets` | 16 avisos na lib, mais 5 nos testes |

Não executados: `test:browser`, `test:fast-refresh`, `test:storybook`, `test:compat`, `devin_acp` e o aplicativo aberto manualmente. Não há medição de cobertura do Rust (`cargo-llvm-cov` não está instalado).

## Rename para Figmify: concluído

O commit `8ea4ae1` renomeou o projeto, inclusive os identificadores persistidos. A decisão é **migrar sem fallback**, porque o app ainda não foi lançado.

- Não há `figforge` nem `vibe web` nos arquivos versionados, nem dentro dos `.fig` de teste.
- No `8ea4ae1` passam o build, os 68 testes TypeScript, os 86 de interface e toda a suíte Rust, incluindo os 4 ignorados. Não repeti o `clippy`.
- As duas reproduções dos itens 1 e 2 dão o mesmo resultado nesse commit.
- Dados de desenvolvimento desta máquina continuam em `~/Library/Application Support/dev.figforge.studio` (skills e templates) e em `~/Library/WebKit/dev.figforge.studio`. O app não os lê mais.

## Achados confirmados

Esforço: P (até meio dia), M (1 a 3 dias), G (mais que isso).

### P0: perda ou corrupção de dados

**Corrigidos em 22 de dezembro de 2026** (itens 1 a 4). As descrições abaixo registram o estado anterior.

- 1: o histórico guarda e restaura os nós alterados e excluídos (`editor/history.rs`).
- 2: um único mecanismo, que preserva ajustes, vale para todos os arquivos abertos (`editor/library.rs`). Desfazer no arquivo do componente reverte as instâncias. `reconcile_instances_for_mutated_symbols` foi removido.
- 3: confirmação ao remover, reabrir e fechar, com item de menu próprio para ⌘Q. Sair pelo Dock ou encerrar a sessão do macOS continua sem aviso. No app aberto conferi apenas a saída pelo menu sem pendências; os diálogos foram testados com o IPC simulado.
- 4: `fs_atomic::write_atomic` para `.fig` e exportações; `write_scoped_file` para o Code Connect, o que também resolveu a escrita do item 5.

Segue em aberto: os comandos **Modo**, **Trocar variante** e a importação de imagem, quando agem dentro de um componente, não atualizam as instâncias na hora, nem no mesmo arquivo nem nos outros. No caso dos outros arquivos, desfazer e refazer em seguida pode levar a mudança a eles.

#### 1. Desfazer e salvar apaga campos do `.fig` — reproduzido
- **Onde:** `editor/mod.rs:87`, `editor/history.rs:99`, `figma/roundtrip.rs:118`.
- **Causa:** `undo` restaura as páginas, mas mantém `deleted_node_ids` e `mutated_node_ids`. Ao salvar, o nó restaurado é descartado do arquivo original e recriado a partir da IR, com perda do que a IR não modela.
- **Reprodução:** acrescentei `miterLimit` e `exportContentsOnly` (campos do schema que a IR não modela) aos nós do showcase, excluí o maior frame, desfiz e salvei. A árvore na tela fica idêntica, mas **47 nós perdem os dois campos** no arquivo. Também mudam `effects` (some `showShadowBehindNode: false`) e `strokeAlign` em 20 nós, sem efeito visível nesse arquivo, porque nenhum deles tem traço.
- **Correção:** calcular alterados e excluídos ao salvar, comparando com as páginas originais. Alternativa: guardar os dois conjuntos em cada `HistoryEntry` e restaurá-los no `undo`/`redo`.
- **Teste:** para excluir, editar e duplicar: fazer → desfazer → salvar deve gerar o mesmo `nodeChanges` de salvar sem tocar no documento, incluindo um campo não modelado.
- **Esforço:** M. **Risco:** médio, por mexer no round-trip.

#### 2. Propagação de componente diverge do arquivo e apaga ajustes — reproduzido
- **Onde:** `lib.rs:337`, `editor/components.rs:535`, e o mesmo fluxo em `mcp_server/mod.rs`.
- **Causa:** há dois mecanismos. `follow_edited_components` (`components.rs:447`) roda dentro da transação e preserva ajustes da instância. Depois dele, `reconcile_instances_for_mutated_symbols` copia os campos do mestre sem condição, fora do histórico, inclusive em outros documentos, sem marcá-los como alterados.
- **Reproduções** (raio do componente no DS de 12 para 31):

| Cenário | Na tela | No arquivo da tela |
| --- | --- | --- |
| Editar o DS e salvar a tela | 31 | **12** |
| Editar o DS, desfazer e salvar | **31** (o DS voltou a 12) | 12 |
| Instância ajustada para 5, depois renomear o mestre | **12** (o ajuste some) | não medido |

- **Correção:** manter um único mecanismo, o que preserva ajustes, estendido aos outros documentos, com uma entrada de histórico que cubra todos os afetados.
- **Teste:** os três cenários acima, conferindo também `dirty` e `redo`.
- **Esforço:** M a G. **Risco:** médio.

#### 3. Alterações não salvas são descartadas sem aviso
- **Onde:** `LayerTree.tsx:411` e `App.tsx:383` (remover documento), `lib.rs:184` (reabrir o mesmo caminho). Não há tratamento de fechamento da janela em nenhuma camada.
- **Cenário:** editar e fechar o app, clicar na lixeira do documento ou reabrir o `.fig`. O trabalho se perde. A troca de projeto já confirma (`ProjectHome.tsx:159`), então a proteção existe só nesse caminho.
- **Correção:** reutilizar `unsavedDocuments` (`projects.ts:73`) nos três pontos, tratando `CloseRequested` e a saída pelo menu.
- **Teste:** Playwright para os três fluxos. Depende do item 2, que hoje deixa documentos alterados sem `dirty`.
- **Esforço:** P a M. **Risco:** baixo.

#### 4. Salvamento não atômico
- **Onde:** `roundtrip.rs:385` (`.fig` do usuário), `figma/exporter.rs:62`, `code_connect/mod.rs:337`.
- **Cenário:** disco cheio ou queda no meio do `std::fs::write` deixa o único arquivo truncado.
- **Correção:** extrair o padrão já usado em `acp/files.rs:write_scoped_bytes` (arquivo temporário e `persist`, preservando permissões).
- **Teste:** falha simulada na escrita mantém o original; salvar por cima preserva as permissões.
- **Esforço:** P. **Risco:** baixo.

### P1: segurança e robustez

**Corrigidos em 22 de dezembro de 2026** (itens 5 a 7). As descrições abaixo registram o estado anterior.

- 5: a leitura também passa por `scoped_entry`; um `figmify.connect.json` que seja link impede abrir o projeto, com mensagem.
- 6: até 1 GiB para as entradas do ZIP, somadas, 512 MiB para o bloco de dados Kiwi, 16 MiB para o de schema e cerca de 2 GiB estimados para o conteúdo decodificado (nos arquivos reais medidos, até 15 MB). Bloco corrompido vira erro em vez de ser lido como dado sem compressão. O decodificador Kiwi também recusa valor que não consome bytes, pois um arquivo mínimo podia pedir bilhões de itens. Dois `.fig` reais de 2 e 4 MB continuam abrindo.
- 7: CSP em `tauri.conf.json`. A suíte de interface serve o app com ela (`tests/studio/app.mjs`). No bundle de debug conferi abertura de projeto, Canvas em `skia-webgl`, IPC, prévia isolada, imagens `data:` e `blob:`, um iframe local e o bloqueio de script injetado.

#### 5. Code Connect ignora as proteções de arquivos do repositório
- **Onde:** `code_connect/mod.rs:326-343`, chamado por `lib.rs:824` e pela carga do repositório.
- **Cenário:** um repositório traz `figmify.connect.json` como link simbólico. Exportar sobrescreve o destino fora do projeto. A regra do `AGENTS.md` manda passar por `acp/files.rs`, e os perfis de Design System já fazem isso.
- **Correção:** usar `scoped_entry` na leitura e `write_scoped_file` na escrita.
- **Teste:** link para fora do repositório é recusado nos dois sentidos.
- **Esforço:** P. **Risco:** baixo. Confirmado por leitura, sem reprodução.

#### 6. Descompressão sem limite
- **Onde:** `figma/parser.rs:430` (entradas do ZIP) e `parser.rs:504-530` (`zstd`, DEFLATE, zlib).
- **Cenário:** um `.fig` ou uma colagem pequena expande até esgotar a memória.
- **Também:** em um bloco sem o número mágico do `zstd`, se DEFLATE e zlib falham, ele é tratado como dado sem compressão, o que esconde o erro real.
- **Correção:** limitar bytes por entrada e no total, com `take(limite)`, e retornar um erro claro.
- **Teste:** há testes que recusam bytes que não são `.fig` (`workspace/library.rs:326`, `workspace/project.rs:451`). Não encontrei teste de ZIP ou Kiwi truncado, nem de expansão excessiva.
- **Esforço:** P a M. **Risco:** baixo, desde que o limite comporte arquivos reais.

#### 7. CSP desativada
- **Onde:** `tauri.conf.json`, `"csp": null`.
- **Situação:** não encontrei injeção explorável. É uma camada de defesa ausente em um app que renderiza conteúdo de arquivos externos.
- **Correção:** definir uma CSP que permita WASM (CanvasKit), `data:` e a prévia. **Testar** com o app empacotado.
- **Esforço:** M. **Risco:** médio de quebrar a renderização.

### P2: design e desempenho

#### 8. 32 comandos Tauri síncronos
- **Onde:** `open_fig_file`, `save_fig_file`, `dispatch_editor_ops`, `undo/redo`, `export_asset_file`, entre outros em `lib.rs`.
- **Cenário:** no Tauri v2, comando sem `async` roda na thread principal. Parse, layout e gravação travam a janela, alguns com o lock do workspace.
- **Correção:** `async` com `spawn_blocking`. Antes, numerar os snapshots, para que uma resposta antiga não sobrescreva uma nova no frontend.
- **Esforço:** M. **Risco:** médio. O tempo de travamento não foi medido.

#### 9. Cada edição copia o workspace inteiro
- **Onde:** `workspace/mod.rs:251` (todos os documentos, com imagens em `data:`, vão pelo IPC) e `editor/mod.rs:57,67` (duas cópias das páginas por entrada, até 100).
- **Correção:** primeiro medir com um `.fig` grande. Depois, enviar só o documento alterado, servir imagens por hash e guardar diferenças no histórico.
- **Esforço:** G. **Risco:** alto. Impacto não medido. Fazer depois dos itens 1 e 2, que mexem nas mesmas estruturas.

#### 10. Contratos por texto entre módulos
- **Onde:** `result["figmify"]["changedFiles"]` atravessa `acp/client.rs`, `lib.rs:1219`, `skills.rs` e `template_studio.rs`. O modo "somente design" é deduzido do prefixo do prompt (`client.rs:805`).
- **Cenário:** uma chave ou um texto alterado em um só lado desliga o comportamento sem erro de compilação.
- **Correção:** struct `TurnSummary` e `Mode` como parâmetro de `send_prepared_prompt`.
- **Esforço:** P a M. **Risco:** baixo.

#### 11. `lib.rs` concentra comandos e orquestração
- **Onde:** 1.432 linhas; `acp_send_prompt` (`lib.rs:1039`) tem 217 e mistura validação, prompt, captura, comparação visual e prévia.
- **Corte:** `commands/{documents,design_system,code_connect,acp}.rs` e um módulo do pedido com as fases preparar, executar e concluir.
- **Teste antes:** com o mock ACP, cobrir cancelamento em cada fase e erro do agente liberando `canvas_write`.
- **Esforço:** M. **Risco:** médio.

#### 12. Componentes React grandes demais
- **`CanvasViewport.tsx`** (2.334 linhas, cerca de 25 `useState`): `handlePointerMove` com 235 linhas, atalhos de teclado em um efeito de cerca de 220 e perto de 960 linhas de JSX. Corte: máquina de gestos pura em `src/lib`, hooks de zoom/pan e teclado, componentes de toolbar, réguas e sobreposições.
- **`App.tsx`** (1.135 linhas, cerca de 25 `useState`): a tripla documento/frame/nó é atualizada à mão em vários fluxos. Corte: `useSelection` e `src/lib/tree.ts`.
- **Erros engolidos:** `App.tsx:493` e `503` tratam qualquer falha de undo/redo como "nada a desfazer". Não há `ErrorBoundary`: uma exceção de renderização deixa a janela em branco.
- **Esforço:** G, em fatias. `ErrorBoundary` e os `catch`: P. **Risco:** médio.

#### 13. CI com pontos cegos
- Sem `clippy`; `test:browser` e `test:fast-refresh` não rodam; só macOS; sem cobertura.
- **Correção:** zerar os 21 avisos e adicionar `clippy -D warnings`; um job semanal para navegador e Fast Refresh.
- **Esforço:** P. **Risco:** baixo.

## Lacunas de teste

| Área crítica | O que existe | O que falta | Prioridade |
| --- | --- | --- | --- |
| Undo/redo com gravação | undo e redo na memória | salvar depois de desfazer ou refazer (itens 1 e 2) | P0 |
| Abrir e salvar pela interface | 37 de 63 comandos sem simulação em `tests/studio/tauri.mjs` | abrir, salvar, desfazer, refazer, remover documento | P0 |
| Arquivo inválido | recusa de bytes que não são `.fig` | coberto: ZIP e Kiwi truncados, expansão excessiva | feito |
| Code Connect em disco | exportação e carga normais | coberto: links simbólicos e falha de escrita | feito |
| Pedido ao agente | mock ACP e ponte MCP | coberto: erro do agente, cancelamento antes e durante o envio, segundo pedido. Faltam as fases que dependem do Chrome (captura e comparação) | parcial |
| `figmaGeometry.ts` | 31% das linhas | hit-test, snapping, redimensionamento | P2, antes do item 12 |

As proteções de `acp/files.rs`, a validação de URL local e o MCP somente leitura em Code já têm testes diretos.

## Ordem sugerida

| Etapa | Conteúdo | Por quê |
| --- | --- | --- |
| 1 | Item 4 e item 5 | pequenos e isolados |
| 2 | Testes P0, depois itens 1, 2 e 3 | perda de trabalho |
| 3 | Itens 6, 10 e 13 | robustez e rede de proteção |
| 4 | Testes de caracterização, depois itens 8, 11 e 12 | refatorar com proteção |
| 5 | Medir e então tratar o item 9; avaliar o item 7 | mudanças de maior risco |

## Observados, sem prioridade

- Funções muito longas: `apply_ops_to_document` (527 linhas), `read_layer` (458), `build_document_from_message` (372), `normalize_node_changes_for_real_figma` (371).
- `figma/showcase.rs` (1.725 linhas) parece servir só a testes e geração de referências, mas é compilado na lib.
- Tipos TypeScript espelham as structs Rust à mão. Gerá-los evitaria divergência.

## Limites desta análise

Revisão dirigida por risco, não linha a linha. `browser.rs`, `code_browser.rs`, `fast_refresh/`, `storybook/`, `design_systems/`, o servidor MCP e o renderizador Skia tiveram leitura parcial ou nenhuma. A ausência de achados nessas áreas não significa que estejam corretas.
