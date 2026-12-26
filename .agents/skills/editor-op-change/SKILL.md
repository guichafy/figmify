---
name: editor-op-change
description: >-
  Fluxo para criar ou alterar operações de edição visual (EditorOp), histórico
  Undo/Redo, propagação entre documentos abertos, Auto Layout (taffy), Variable
  Modes ou composição via MCP em src-tauri/src/editor/ e nos painéis de edição
  do frontend. Use ao adicionar novos tipos de edição no Canvas ou Inspetor.
---

# Criar ou alterar operação do Editor (`EditorOp`)

Garante que toda mutação visual no Figmify permaneça consistente entre Canvas, Undo/Redo, bibliotecas `.ds.fig`, Auto Layout, servidor MCP e gravação `.fig`.

## Pré-condições

Leia [src-tauri/src/editor/AGENTS.md](../../../src-tauri/src/editor/AGENTS.md), [src/editor/AGENTS.md](../../../src/editor/AGENTS.md) e [src/canvas/AGENTS.md](../../../src/canvas/AGENTS.md).

## Passo a passo

1. **Modele a operação no esquema canônico (`ops.rs`):**
   - Adicione ou ajuste a variante em `EditorOp` em [src-tauri/src/editor/ops.rs](../../../src-tauri/src/editor/ops.rs) e atualize o tipo espelho em [src/types/index.ts](../../../src/types/index.ts).
   - Aplique a mutação dentro de `apply_ops_to_document`, registrando corretamente todos os IDs em `mutated_node_ids` / `deleted_node_ids`.

2. **Preservação de Histórico e Propagação Cross-File:**
   - Confirme que a operação roda pelo fluxo transacional de [src-tauri/src/editor/library.rs](../../../src-tauri/src/editor/library.rs) e [src-tauri/src/editor/history.rs](../../../src-tauri/src/editor/history.rs).
   - Se a operação puder editar um componente mestre (`SYMBOL`), verifique se as instâncias no mesmo arquivo e em outros documentos abertos recebem a atualização preservando overrides locais, marcam os documentos afetados como `dirty` e revertem no `undo`.
   - Mantenha `mutated_node_ids` e `deleted_node_ids` restauráveis no `undo`/`redo` para não perder campos Kiwi ao salvar.

3. **Auto Layout, Propriedades Nativas e Variable Modes:**
   - Se a operação alterar dimensões, padding, espaçamento ou filhos de frames com Auto Layout, garanta recálculo determinístico via [src-tauri/src/editor/layout.rs](../../../src-tauri/src/editor/layout.rs) (`taffy`).
   - Se alterar propriedades nativas de instância (`VARIANT`, `BOOLEAN`, `TEXT`, `INSTANCE_SWAP`), sincronize [src-tauri/src/editor/components.rs](../../../src-tauri/src/editor/components.rs), [src/editor/InstancePropsEditor.tsx](../../../src/editor/InstancePropsEditor.tsx) e as ferramentas MCP `set_instance_properties` / `instantiate_component`.
   - Preserve a separação ortogonal entre Active Design System e Variable Modes ([src-tauri/src/editor/modes.rs](../../../src-tauri/src/editor/modes.rs)), mantendo resolução independente por coleção (`active_modes` e `set_collection_mode`).

4. **Composição MCP e Renderizadores:**
   - Se a propriedade puder ser criada por agentes em `compose_frame`, exponha o mapeamento em [src-tauri/src/editor/compose.rs](../../../src-tauri/src/editor/compose.rs) e [src-tauri/src/mcp_server/compose.rs](../../../src-tauri/src/mcp_server/compose.rs) (mantendo o limite de 128 camadas).
   - Se alterar aparência renderizada, atualize de forma consistente [src/canvas/DomSvgRenderer.tsx](../../../src/canvas/DomSvgRenderer.tsx), [src/canvas/SkiaCanvasRenderer.tsx](../../../src/canvas/SkiaCanvasRenderer.tsx) e [src/canvas/exporter.ts](../../../src/canvas/exporter.ts), centralizando cálculos geométricos em [src/lib/figmaGeometry.ts](../../../src/lib/figmaGeometry.ts).

5. **Valide do backend à interface:**

```bash
pnpm test:rust
pnpm test:figma
pnpm build
pnpm test
pnpm test:studio
```

Se tiver alterado `mcp_server/compose.rs`, rode também:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored
```
