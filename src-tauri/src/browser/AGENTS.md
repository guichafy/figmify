# src-tauri/src/browser — Chrome Isolado, CDP e Revisão Visual

Controla a aba compartilhada do Chrome em Code, a ponte com Chrome DevTools MCP e a medição visual 1× contra o Canvas.

## Mapa do módulo

- [mod.rs](mod.rs) — `Browser`: ciclo de vida do Chrome em perfil temporário, cliente CDP WebSocket, validação de URLs locais, ações tipadas e espera de ativação da página (`PageLoad`).
- [code_browser.rs](code_browser.rs) — comandos Tauri (`open_code_browser`, `share_code_browser`, `compare_code_browser`, `code_browser_action`, `inspect_code_browser_element`, `close_code_browser`), `PreviewSlot`, integração com `chrome-devtools-mcp` e finalização de prévia (`finish_preview`). Modo isolado pode abrir, comparar (fora de turno Design) e fechar durante um turno ativo; compartilhar ou encerrar aba compartilhada exige o lock de turno.
- [inspect.rs](inspect.rs) e [inspect.js](inspect.js) — inspeção somente leitura do elemento e da árvore React (`__reactFiber$`) em `(x, y)` com navegação de ancestrais, sanitização de caminhos de origem relativos ao repositório e bloqueio de leitura de valores de campos de entrada sensíveis.
- [freeze.js](freeze.js) e [diagnostics.rs](diagnostics.rs) — pausa reversível de animações durante a seleção e registro limitado de categorias e posições de erros do Chrome.
- [capture.js](capture.js) e [capture.rs](capture.rs) — medição local do DOM e importação de um frame editável em uma transação do Canvas.
- [viewports.rs](viewports.rs) — grade de prévias independentes da aba usada para comparação em 1×.
- [comparison.rs](comparison.rs) e [comparison.js](comparison.js) — preparação da aba na origem `(0, 0)`, ocultação temporária de scrollbars, estabilização de animações CSS/Web Animations e restauração integral da aba.
- [visual_review.rs](visual_review.rs) — `ReferenceCache` (rasterização 1× da referência DOM/SVG em Chrome offline isolado), `Review` e `Gate` (limite de 6 verificações MCP por pedido).
- [visual_diff.rs](visual_diff.rs) — comparação pixel a pixel 1× sobre fundo branco, limiar `> 16` por canal RGB e ranking das até 12 regiões mais divergentes.
- [tests.rs](tests.rs) — testes unitários e testes reais `chrome_*` (`pnpm test:browser`).

## Invariantes críticos

- **Fronteira nativa de segurança:** a porta CDP e o caminho do executável do Chrome ficam exclusivamente no Rust; o frontend só envia um ID opaco de sessão e ações tipadas (`BrowserAction`).
- **Validação de URL local:** aceite apenas `localhost`, `127.0.0.1` e `[::1]` com porta explícita, bloqueie a porta do app (`1420`) e a porta CDP, e imponha o teto de 8.192 bytes na URL completa (incluindo query e fragmento).
- **Leitura separada de ações:** refazer uma captura ou aguardar ativação da página (`Page.getNavigationHistory` após `Target.targetInfoChanged`/`Page.frameStoppedLoading`) **nunca** pode repetir clique, navegação ou recarga. Não adicione reload automático para mascarar falhas de transporte.
- **Isolamento da referência visual:** o HTML DOM/SVG do Canvas só é renderizado em um Chrome temporário offline sem scripts nem rede; nunca envie a referência para a aba compartilhada da implementação.
- **Estabilidade de medição (100 ms):** se duas capturas separadas por ≥ 100 ms diferirem, retorne `AppError::UnstableComparison`, suspenda aquela medição e mantenha a prévia funcionando; restaure sempre rolagem e animações da aba ao terminar (inclusive em erro ou cancelamento).
- **Critério de prévia salva (`finish_preview`):** salvar `.figmify/preview-<id>.png` exige mudança real no digest dos arquivos do repositório (`workspace::repository_files::implementation_digest`) **e** edição ACP ou mudança real de pixels — nunca salve por rolagem/animação pura ou edição revertida.
- **Filtro de teste preservado:** mantenha `mod tests;` em `browser/mod.rs` para que `pnpm test:browser` (`browser::tests::chrome_`) continue encontrando os testes reais.

## Validação e skill

Use a skill [`browser-visual-review`](../../../.agents/skills/browser-visual-review/SKILL.md) ao mexer neste módulo.

```bash
pnpm test:rust
pnpm test:browser
```
