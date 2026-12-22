# src-tauri/src/editor — Grafo de Cena, Transações e Auto Layout

Motor de edição visual do Figmify: garante que toda alteração (Canvas, inspetor, atalhos, templates ou MCP) siga o mesmo modelo transacional.

## Mapa do módulo

- [mod.rs](mod.rs) — `TransactionRequest`/`TransactionResponse`, coordenação de transações e criação de documentos em branco.
- [ops.rs](ops.rs) — esquema canônico `EditorOp` e aplicação de mutações no grafo de cena.
- [history.rs](history.rs) — `HistoryStack` por documento com coalescing de gestos, marcação `dirty`, lotes de IA e rastreamento de `mutated_node_ids`/`deleted_node_ids`.
- [library.rs](library.rs) — execução, `undo` e `redo` sobre o workspace inteiro, propagando edições de componentes mestres para instâncias no mesmo arquivo e entre arquivos abertos (`.ds.fig` → telas).
- [components.rs](components.rs) — promoção para `SYMBOL`, Component Sets (variantes), instanciação e troca de variante preservando overrides.
- [layout.rs](layout.rs) — motor determinístico de Auto Layout com `taffy`.
- [modes.rs](modes.rs) — Variable Modes ortogonais (`dark`, `light`, `high-contrast` e coleções nativas `.fig`).
- [compose.rs](compose.rs) e [templates.rs](templates.rs) — composição em lote (`compose_frame`, limite de 128 camadas) e layouts compartilhados entre criação de projetos e simulador.
- [images.rs](images.rs) — importação e substituição de preenchimentos de imagem com suporte a undo/redo.

## Invariantes críticos

- **Toda mutação passa por `EditorOp`:** não altere `ParsedFigDocument` por fora de `ops.rs` e `library.rs`, pois isso quebra `HistoryStack`, `taffy` e o round-trip `.fig`.
- **Undo/Redo lossless (`history.rs`):** cada entrada de histórico deve restaurar não apenas as páginas, mas também `mutated_node_ids` e `deleted_node_ids`, garantindo que `fazer → desfazer → salvar` não descarte campos Kiwi não modelados na IR.
- **Um único mecanismo de propagação (`library.rs`):** alterações em um componente mestre propagam para instâncias preservando overrides já ajustados; desfazer no arquivo do componente reverte as instâncias afetadas nos documentos abertos, enquanto desfazer em uma tela não reverte o mestre. Nunca reintroduza reconciliação paralela fora do histórico.
- **Separação ortogonal em `modes.rs`:** o **Active Design System** (TopBar) define marca, stack, componentes e `referenceTokens`; **Variable Modes** definem apenas aparência/contexto dentro do DS ativo. Nunca misture os dois conceitos.
- **Paridade de layout (`layout.rs`):** caixas `(x, y, width, height)` computadas por `taffy` são a fonte única de verdade para DOM/SVG, Skia, MCP e gravação `.fig`.
- **Composição segura (`compose.rs`):** construa cada camada como `EditorOp` antes de aplicar ao documento, respeitando o limite de 128 camadas por transação.

## Validação e skill

Use a skill [`editor-op-change`](../../../.agents/skills/editor-op-change/SKILL.md) ao criar ou alterar operações.

```bash
pnpm test:rust
pnpm test:figma
```
