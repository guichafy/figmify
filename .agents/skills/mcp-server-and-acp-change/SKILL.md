---
name: mcp-server-and-acp-change
description: >-
  Protocolo ponta a ponta para adicionar ou alterar ferramentas no servidor MCP
  embutido (src-tauri/src/mcp_server/), provedores/sessões ACP
  (src-tauri/src/acp/), isolamento de permissões ou prompts de turno. Inclui
  receita de dogfooding do servidor MCP local.
---

# Alterar servidor MCP embutido e integração ACP

Garante separação rígida de privilégios entre **Canvas & IR** e **Code**, compatibilidade multi-provedor (**Devin CLI**, **Claude Code**, **Codex** e **Personalizado**) e higiene de schemas MCP.

## Antes de editar

Leia [src-tauri/src/mcp_server/AGENTS.md](../../../src-tauri/src/mcp_server/AGENTS.md) e [src-tauri/src/acp/AGENTS.md](../../../src-tauri/src/acp/AGENTS.md).

## Passo a passo

1. **Defina o nível de acesso da ferramenta MCP (`src-tauri/src/mcp_server/mod.rs`):**
   - **Leitura (`Access::ReadOnly`):** disponível em Canvas, Code e snapshot de contingência. Nunca faz chamadas de rede nem altera disco/Canvas.
   - **Escrita no Canvas (`Access::Canvas`):** disponível apenas durante um turno de Design (`CanvasAccess` guard ativo). Toda mutação passa por `crate::editor` (`EditorOp` + `HistoryStack` + `library.rs`), usa rótulos `"Agente: ..."` e respeita o teto de 128 camadas por transação. `save_fig_document` fica restrita a `Access::Standalone`, e `apply_shadcn_theme` no MCP força `allow_disk_sync = false`.
   - **Comparação visual em Code:** apenas `compare_preview_to_figma` com `{}` sob `browser::visual_review::Gate` (máx. 6 chamadas por pedido).

2. **Preserve compatibilidade de schema e protocolo:**
   - Negocie `SUPPORTED_MCP_PROTOCOL_VERSIONS` (`2025-11-25`, `2025-06-18`, `2025-03-26`, `2024-11-05`) e mantenha `initialize.instructions` conciso e fiel às ferramentas disponíveis.
   - Evite `oneOf`/`anyOf` em itens de array como `compose_frame.elements` (compatibilidade com Codex/OpenAI e Claude) e declare `additionalProperties` explícito em mapas livres (ex.: `variantProps`).

3. **Alinhe o cliente ACP, prompts e segurança (`src-tauri/src/acp/`):**
   - Em `Mode::Design`, mantenha escrita em disco bloqueada (`fs.writeTextFile = false`, `disallowedTools` no Claude Code, `read-only` no Codex).
   - Todo acesso a arquivos relativos ao repositório passa por [files.rs](../../../src-tauri/src/acp/files.rs) (comparação Unicode-safe `is_protected` contra `.git`, `.ssh`, `.devin`, `.claude`, `.codex`, `.vscode`, `.mcp.json`).
   - Nunca encaminhe `env`, tokens (`FIGMIFY_MCP_BRIDGE_TOKEN`), URLs/argumentos de MCP ou `_meta` arbitrário para a UI, logs ou [details.rs](../../../src-tauri/src/acp/details.rs)/[inventory.rs](../../../src-tauri/src/acp/inventory.rs).
   - Se a nova ferramenta mudar o fluxo de Design ou Code, atualize [turn.rs](../../../src-tauri/src/acp/turn.rs) e, se alterar a contagem de ferramentas anunciadas, atualize [src-tauri/src/mcp_server/AGENTS.md](../../../src-tauri/src/mcp_server/AGENTS.md), [README.md](../../../README.md) e [docs/code-e-agente.md](../../../docs/code-e-agente.md) (verificado por `pnpm check:harness`).

4. **Dogfooding local do servidor MCP (diagnóstico sob demanda):**
   - Para testar manualmente handshake `initialize`, `tools/list` ou inspecionar um snapshot de workspace sem subir a UI:

```bash
cargo build --manifest-path src-tauri/Cargo.toml --locked --bin figmify
# Modo somente leitura contra um snapshot JSON de teste:
printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}\n{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}\n' \
  | ./src-tauri/target/debug/figmify --mcp-server /caminho/snapshot.json --read-only
```

## Validação obrigatória

```bash
pnpm test:rust
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored
pnpm test:agent
pnpm check:harness
```
