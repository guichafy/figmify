# src-tauri/src/mcp_server — Servidor MCP Embutido e Ponte Loopback

Expõe o estado do Figmify ao agente ACP via MCP stdio e ponte HTTP loopback autenticada.

## Mapa do módulo

- [code_context.rs](code_context.rs) — consultas adicionais exclusivas da ponte ao vivo de Code.
- [mod.rs](mod.rs) — servidor JSON-RPC 2.0 MCP, despacho de ferramentas, ponte loopback autenticada (`start_guarded_mcp_bridge`, `start_code_mcp_bridge`) e snapshot somente leitura de contingência. Ao desfazer uma edição do Canvas, `reconcile_theme_history` atualiza as referências pendentes do tema em memória.
- [external.rs](external.rs) — sessão de leitura local iniciada explicitamente e cliente stdio da CLI.
- [activity.rs](activity.rs) — histórico limitado por projeto com parâmetros filtrados.
- [batch.rs](batch.rs) — atualizações de até 128 camadas em uma única transação.
- [context.rs](context.rs) — `get_implementation_context` paginado com medidas exatas em unidades de origem (apenas camadas visíveis).
- [compose.rs](compose.rs) — implementação de `compose_frame` (recursivo com Auto Layout, tokens, modos e instâncias reais) e `instantiate_component` via `crate::editor::compose`.
- [conversion.rs](conversion.rs) — sincronização incremental de componentes, telas e tokens por chave de origem em turnos de Design, com sugestões de Code Connect em memória.
- [tests.rs](tests.rs) — testes de contrato MCP e ponte loopback (incluindo testes `--ignored` que abrem socket loopback).

## Invariantes críticos

- **Separação rígida de privilégios:**
  - Ponte de **Canvas & IR** anuncia ferramentas de leitura e escrita (39 ferramentas, incluindo `list_component_sets`, `list_variable_collections`, `instantiate_component`, `set_instance_properties`, `set_collection_mode` e `apply_shadcn_theme` estritamente em memória com `allow_disk_sync = false`), mas mutações só são aceitas enquanto `canvas_write` estiver ativo durante um turno de design (`CanvasAccess` guard).
  - Ponte de **Code** usa token e endpoint separados, é estritamente **somente leitura** (21 ferramentas, incluindo `list_component_sets` e `list_variable_collections`) e só pode acionar `compare_preview_to_figma` no escopo do gate visual ativo.
  - Snapshot de contingência em disco é sempre somente leitura (`mcp_read_only: true`).
- **Mesmo pipeline de edição:** toda ferramenta de escrita (`compose_frame`, edições de camada) deve passar por `crate::editor` (`EditorOp` + `HistoryStack` + `library.rs`) e respeitar o limite de 128 camadas por transação.
- **Consistência IR ↔ MCP:** `get_implementation_context` e a IR resolvem instâncias Code Connect com a mesma prioridade: valor fixo > override > variante > valor padrão.
- **Limites de comparação visual:** `compare_preview_to_figma` aceita `{}` e respeita o teto de 6 consultas por pedido controlado por `browser::visual_review::Gate`.
- **Negociação MCP e higiene de schemas:** `initialize` negocia `SUPPORTED_MCP_PROTOCOL_VERSIONS` (`2025-11-25`, `2025-06-18`, `2025-03-26`, `2024-11-05`) e inclui `instructions` curtas. `compose_frame` não usa `oneOf` em `elements.items` (compatibilidade com Codex/OpenAI e Claude), e `switch_instance_variant.variantProps` declara `additionalProperties: { type: "string" }`.
- **Rótulos neutros:** operações de escrita registram rótulos `"Agente: ..."` no histórico Undo/Redo e `create_document` usa `"AgentScreen.fig"` como nome padrão.
- **Segurança da ponte:** credenciais/tokens de loopback passam apenas via `FIGMIFY_MCP_BRIDGE_TOKEN` no ambiente do servidor filho e nunca devem aparecer em logs, erros ou `acp/details.rs`.

## Validação e skill

Use a skill [`mcp-server-and-acp-change`](../../../.agents/skills/mcp-server-and-acp-change/SKILL.md) ao alterar ferramentas, schemas ou privilégios do servidor MCP.

```bash
pnpm test:rust
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored
pnpm check:harness
```
