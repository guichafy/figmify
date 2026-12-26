# Design System shadcn/ui nativo no Figma: plano de implementação

> **Para agentes:** SUB-SKILL OBRIGATÓRIA: use `superpowers:subagent-driven-development` (recomendado) ou `superpowers:executing-plans` para implementar este plano tarefa por tarefa. Os passos usam caixas (`- [ ]`).

**Objetivo:** entregar prototipagem nativa completa de `shadcn/ui` no Canvas do Figmify — com motor de variáveis multi-coleção, propriedades nativas de componente (`VARIANT`/`BOOLEAN`/`TEXT`/`INSTANCE_SWAP`), biblioteca offline `ShadcnUI.ds.fig` (20 componentes + 32 ícones + 8 estilos), temas `tweakcn`/`shadcn/ui Create`, compatibilidade com kits `.fig` da comunidade e evolução do agente de código no modo Figma — mantendo paridade 1:1 com o app React em **Code**.

**Arquitetura:** o núcleo Figma/Editor em Rust ganha suporte nativo a múltiplas coleções de variáveis simultâneas (cores, dimensões e fonte), propagação unilateral de `VariableChange` em `editor/library.rs`, e `componentPropDefs`/`componentPropRefs`/`componentPropAssignments`. Sobre esse mesmo motor operam (1) o gerador declarativo offline `src-tauri/src/figma/shadcn_kit/`, (2) o importador/sincronizador seguro `src-tauri/src/design_systems/shadcn_theme.rs`, (3) o normalizador comunitário `src-tauri/src/code_connect/shadcn_match.rs`, (4) as novas ferramentas MCP + `compose_frame` aninhado em `Mode::Design`, e (5) a UI de prototipagem em `Assets`, `DesignEditorPanel` e `ShadcnThemeDialog`.

**Tecnologias:** Rust, Tauri v2, Kiwi v101 (`figma_schema_v101.bin`), `taffy`, React 19, TypeScript, Tailwind CSS v4, `radix-ui@1.9.1`, Playwright. Nenhuma dependência npm nova no app gerado (`package-lock.json` intocado) nem novas crates Rust obrigatórias.

**Spec:** [Design System shadcn/ui nativo no Figma](../specs/2026-12-25-shadcn-figma-design-system-design.md), aprovada em 25/12/2026 com Opção A em todas as decisões (worktree sincronizada com `main` `b0e2946`).

## Restrições globais

- **Figma 100% offline:** zero `reqwest` ou chamadas HTTP em `src-tauri/src/figma/`.
- **Pipeline transacional único:** toda edição visual passa por `EditorOp` + `HistoryStack` + `taffy` + `editor/library.rs`.
- **Round-trip lossless:** `fazer → desfazer → salvar` preserva `KiwiSchema`, campos Kiwi não modelados, `images/*` e `thumbnail.png`. Nunca regenerar fixtures em `src-tauri/tests/fixtures/figma/`.
- **Separação Canvas vs. Code:** `Mode::Design` nunca escreve arquivos no repositório (inclusive `apply_shadcn_theme` via MCP opera somente no Canvas/memória); ponte MCP de Code é estritamente somente leitura; schemas MCP nunca usam `oneOf`.
- **Segurança de arquivos:** toda escrita no repositório (`theme.css`, `index.html`, `components.json`, `.figmify/design-systems.json`) passa por `crate::acp::files` (sem symlinks nem travessia) e gravação atômica.
- **Paridade do app gerado:** todo import do catálogo e Code Connect do perfil embutido `shadcn-ui` existe como `.tsx` idiomático em `src-tauri/templates/web/stacks/shadcn/src/components/ui/` usando apenas o `radix-ui@1.9.1` já pinado em `package.json`. Projetos `shadcn-ui` novos nascem no modo `Dark` por padrão.
- **Idioma e estilo:** textos da UI e docs em português do Brasil com acentuação; identificadores, comentários e testes em inglês; `invoke` exclusivamente em `src/lib/tauri.ts`; não rodar `cargo fmt` no projeto todo.
- **Skills obrigatórias por domínio:** seguir `tauri-ipc-command`, `figma-roundtrip-change`, `editor-op-change` e `studio-e2e-test`, lendo o `AGENTS.md` local de cada módulo antes de editar.
- **Commits:** o `AGENTS.md` só permite commit quando o usuário autorizar. Cada tarefa traz a mensagem sugerida; sem autorização explícita de commit, manter o diff limpo para revisão.

## Foco da revisão

Cinco classes de entrada ou modos de falha que a spec implica e que mais afetariam um usuário — cada uma travada por teste na tarefa dona do código:

1. **Cadeias cíclicas ou multi-salto de `VARIABLE_ALIAS` entre coleções** (`A → B → A` ou `Semântico → Primitivo` em `.fig` importado): nunca entram em loop infinito, resolvem respeitando o modo ativo de cada coleção e sobrevivem a salvar/reabrir (Tarefa 1).
2. **Trocar variante após customizar `BOOLEAN`, `TEXT` e `INSTANCE_SWAP`** (ex.: ligar `showLeftIcon`, trocar ícone para `plus`, alterar `label`, depois mudar `variant=default` → `outline` → `destructive`): todos os overrides e o ícone trocado permanecem intactos no Canvas e no `.fig` salvo (Tarefa 2).
3. **CSS `tweakcn` malformado/hostil e contraste WCAG em sincronização explícita** (`url(...)`, `</style>`, regras fora de `:root`/`.dark`, arquivo > 256 KiB, OKLCH inválido; além de `--input: #e4e4e7` no tema claro): entradas hostis são rejeitadas sem alterar estado; sincronização explícita grava os valores exatos do tema em `theme.css` com alerta de contraste na prévia e ajusta apenas a classe `dark` em `index.html` (Tarefa 5).
4. **Arquivos `.fig` comunitários misturando camada `OC /` (Obra) e componentes ausentes do repositório** (`OC / Timeline`, `UI / Accordion`, `Primitives/Button`): `OC /` nunca vira falso positivo de `@shadcn`, componentes ausentes não geram vínculos falsos em `auto_discover_code_connect` e vínculos manuais nunca são sobrescritos (Tarefa 6).
5. **Segurança e limites do agente no modo Figma (`Mode::Design`):** `apply_shadcn_theme` via MCP nunca grava `theme.css`/`components.json` mesmo se o modelo passar `syncToCode: true`; `compose_frame` recursivo acima de 128 nós totais ou profundidade > 6 falha atomicamente sem deixar nós parciais; ferramentas de escrita são recusadas na ponte somente leitura de Code (Tarefa 7).

## Mapa de arquivos

| Arquivo | Responsabilidade |
| --- | --- |
| `src-tauri/src/figma/parser.rs` | `ComponentPropDef`, `active_modes`, `collection_id`, leitura Kiwi de `componentPropDefs`/`componentPropRefs`/`componentPropAssignments` e `variableConsumptionMap` expandido |
| `src-tauri/src/figma/roundtrip/mod.rs`, `variants/mod.rs` | Emissão/patch lossless de `VARIABLE_SET`, `VARIABLE`, `variableConsumptionMap`, `componentPropDefs` (4 tipos) e overrides de visibilidade/sub-instância |
| `src-tauri/src/editor/ops.rs`, `modes.rs`, `components.rs`, `history.rs`, `library.rs` | `SetCollectionMode`, `UpdateDocumentVariables`, `SetInstanceProperty`, resolução multi-coleção + `taffy` + propagação unilateral `VariableChange` |
| `src-tauri/src/figma/shadcn_kit/{mod,variables,icons,components,templates}.rs` | Gerador offline de `ShadcnUI.ds.fig` (3 páginas, 2 coleções, 32 ícones Lucide, 20 `ComponentSet`s) e templates iniciais com instâncias reais |
| `src-tauri/src/workspace/web_app/{color,scheme,tests}.rs` | Compartilhamento da tabela de 32 tokens shadcn e helper `Color` OKLCH/HSL/RGB/HEX → `RgbaColor`/WCAG |
| `src-tauri/templates/web/stacks/shadcn/` | 20 componentes `.tsx` idiomáticos sobre `radix-ui@1.9.1` + `components.json` (`radix-vega`, `lucide`) |
| `src-tauri/src/design_systems/{mod,shadcn_theme}.rs`, `figma/tokens.rs` | Perfil `shadcn-ui` completo (20 componentes, 32 tokens), parser `tweakcn` + presets `shadcn/ui Create`, sync explícito 1:1 e exportação `@theme inline` |
| `src-tauri/src/workspace/project.rs` | Criação automática de `Biblioteca.ds.fig` em projetos `shadcn-ui` e comando `attach_shadcn_library` |
| `src-tauri/src/code_connect/{mod,shadcn_match}.rs`, `figma/ir.rs` | Auto-discover normalizado para os 4 kits comunitários e classificação `obra_custom`/`shadcn_registry_item` em não mapeados |
| `src-tauri/src/editor/compose.rs`, `mcp_server/{mod,compose,context,tests}.rs`, `acp/{turn,mock_design,tests}.rs` | 6 novas ferramentas MCP, `compose_frame` recursivo com Auto Layout/tokens/variantes reais, prompts ACP e simulador |
| `src-tauri/src/lib.rs`, `src/types/index.ts`, `src/lib/tauri.ts`, `tests/studio/tauri.mjs` | Fronteira IPC completa (Rust → TS → mock Playwright) |
| `src/editor/{LayerTree,CanvasViewport,DesignEditorPanel,InstancePropsEditor,InspectorPanel,CodeConnectCard}.tsx` | Assets com `ComponentSet`s reais, inspetor `VARIANT`/`BOOLEAN`/`TEXT`/`INSTANCE_SWAP`, props em `CodeConnectCard` e seletores multi-coleção |
| `src/design-system/{ShadcnThemeDialog,TokensView,CodeConnectView}.tsx`, `src/App.tsx` | Diálogo **Tema shadcn** (`shadcn/ui Create` + `tweakcn`), cópia `@theme inline` e dicas comunitárias em Code Connect |
| `tests/studio/shadcn-canvas.spec.mjs`, `docs/{guia-de-uso,code-e-agente,product-decisions}.md`, `AGENTS.md` locais | Cobertura E2E Playwright e atualização de documentação |

---

### Tarefa 1: Motor multi-coleção de variáveis, modos combinados e round-trip `.fig`

**Arquivos:**
- Modificar: `src-tauri/src/figma/parser.rs`, `src-tauri/src/figma/roundtrip/mod.rs`, `src-tauri/src/editor/ops.rs`, `src-tauri/src/editor/modes.rs`, `src-tauri/src/editor/history.rs`, `src-tauri/src/editor/library.rs`, `src-tauri/src/editor/mod.rs`, `src-tauri/src/workspace/mod.rs`, `src-tauri/src/lib.rs`, `src/types/index.ts`, `src/lib/tauri.ts`, `tests/studio/tauri.mjs`.

**Interfaces:**
- Consome: `VariableCollection`, `RawFigmaVariable`, `EditorHistoryStore`, `execute_in_workspace` existentes.
- Produz:
  ```rust
  // figma/parser.rs
  // FigNode gains:
  #[serde(default, skip_serializing_if = "HashMap::is_empty")]
  pub active_modes: HashMap<String, String>,
  // RawFigmaVariable gains:
  #[serde(default)]
  pub collection_id: String,

  // editor/ops.rs
  #[derive(Debug, Clone, Serialize, Deserialize)]
  #[serde(rename_all = "camelCase")]
  pub struct VariableUpdate {
      pub collection_name: String,
      pub variable_name: String,
      pub value_type: String, // "COLOR" | "FLOAT" | "STRING"
      pub mode_values: HashMap<String, serde_json::Value>,
  }
  // EditorOp variants:
  EditorOp::SetCollectionMode { node_id: String, collection_id: String, mode_id: String }
  EditorOp::UpdateDocumentVariables { updates: Vec<VariableUpdate>, create_missing: bool }

  // editor/modes.rs
  pub struct VariableChange { /* doc_id + updated variables for unilateral propagation */ }
  pub fn apply_collection_mode_to_node(
      documents: &[ParsedFigDocument],
      doc: &mut ParsedFigDocument,
      node_id: &str,
      collection_id: &str,
      mode_id: &str,
      active_ds: Option<&DesignSystemProfile>,
  ) -> AppResult<Vec<String>>;
  pub fn refresh_document_for_variables(
      documents: &[ParsedFigDocument],
      doc: &mut ParsedFigDocument,
      active_ds: Option<&DesignSystemProfile>,
  ) -> Vec<String>;

  // workspace/mod.rs -> WorkspaceSnapshot gains:
  pub variable_collections: Vec<WorkspaceVariableCollection>,
  // Tauri IPC: apply_collection_mode(doc_id, node_id, collection_id, mode_id) -> AppResult<WorkspaceSnapshot>
  ```

- [ ] **Passo 1: escrever testes que falham cobrindo multi-coleção, dimensões/fonte, ciclo de alias (Foco 1), propagação Undo/Redo e round-trip de variáveis**
  Em `src-tauri/src/editor/modes.rs` (`#[cfg(test)]`), `src-tauri/src/editor/library.rs` e `src-tauri/src/figma/roundtrip/mod.rs`:
  ```rust
  #[test]
  fn multi_collection_modes_apply_color_radius_padding_and_font_simultaneously() {
      // Doc with Theme(Light/Dark) + Style(Vega radius=8 Inter / Lyra radius=0 JetBrains Mono).
      // Apply Theme=Light and Style=Lyra on frame:
      // assert fill matches Light hex, corner_radius == 0.0, auto_layout.padding_left == 14.0,
      // text.font_family == "JetBrains Mono", active_modes has both collection IDs, taffy updated layout.
  }

  #[test]
  fn cyclic_and_multihop_variable_aliases_resolve_without_infinite_loop() {
      // Review Focus #1:
      // Var A -> alias B -> alias A (cycle) must not hang or panic;
      // Var Semantic(Light/Dark) -> alias Primitive(Zinc/950 or Zinc/50) resolves exact color per mode.
  }

  #[test]
  fn update_document_variables_propagates_to_screens_and_reverts_on_library_undo() {
      // Execute UpdateDocumentVariables on library doc -> screen frame fill updates & screen marked dirty.
      // Undo on library -> both library variable and screen frame revert to original hex.
      // Undo on screen does NOT revert library variables.
  }

  #[test]
  fn roundtrip_preserves_new_and_mutated_variables_and_consumption_map() {
      // Serialize brand-new doc with 2 VariableCollections + bound_variables (cornerRadius, itemSpacing, fontFamily)
      // and mutate one variable in an archived doc -> reparse both and assert collections, mode_values and bindings match.
  }
  ```
- [ ] **Passo 2: confirmar que os testes falham**
  Rodar: `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib modes::tests library::tests roundtrip::tests::roundtrip_preserves_new_and_mutated_variables`
  Esperado: FAIL por campos/variantes inexistentes.
- [ ] **Passo 3: implementar modelo, resolução multi-coleção, propagação `VariableChange`, round-trip e IPC**
  - Em `parser.rs`: preencher `RawFigmaVariable.collection_id`; normalizar `variableConsumptionMap` para chaves canônicas (`CORNER_RADIUS`/`TOP_LEFT_RADIUS` → `"cornerRadius"`, `STACK_SPACING` → `"itemSpacing"`, `STACK_PADDING_TOP/RIGHT/BOTTOM/LEFT` → `"paddingTop"`.., `HEIGHT` → `"height"`, `STROKE_WEIGHT` → `"strokeWeight"`, `FONT_FAMILY` → `"fontFamily"`), além de restaurar `active_modes` via `pluginData` quando salvo.
  - Em `modes.rs`: implementar resolução com pilha de coleções ativas por nó (`active_modes` herdado do ancestral + `default_mode_id` da coleção), resolução de alias com `visited: HashSet<String>` e teto de profundidade 8, aplicação de `COLOR` (fills/strokes/texto), `FLOAT` (`corner_radius`, `auto_layout` spacing/paddings, `stroke_weight`, `height`) e `STRING` (`text.font_family`), seguida de `recompute_document_layouts`. Manter `apply_variable_mode_to_node` delegando à coleção que contém `mode_id` ou fallback built-in.
  - Em `history.rs` e `library.rs`: estender `HistoryEntry` com `before_variables`/`after_variables` e `before_collections`/`after_collections` (`Option<Vec<_>>` para custo zero em edições comuns) e `mutated_variable_ids: HashSet<String>` em `DocumentEditState`. Estender `follow_in_others` para detectar mudanças em `variables`/`variable_collections` e propagar `VariableChange` unilateralmente para os outros documentos abertos (re-resolvendo modos e recomputando `taffy`).
  - Em `roundtrip/mod.rs`: emitir `VARIABLE_SET`/`VARIABLE` em documentos novos sem `archive`; em documentos com `archive`, patchear `VARIABLE` cujos IDs constam em `mutated_variable_ids` (mantendo o restante intacto) e gravar `variableConsumptionMap` para `bound_variables` de nós mutados/novos.
  - Em `workspace/mod.rs`, `lib.rs`, `src/types/index.ts`, `src/lib/tauri.ts`, `tests/studio/tauri.mjs`: expor `variableCollections` no `WorkspaceSnapshot` e registrar `apply_collection_mode` seguindo `tauri-ipc-command`.
- [ ] **Passo 4: rodar testes e validar**
  Rodar: `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib modes library roundtrip && pnpm check:harness`
  Esperado: PASS.
- [ ] **Passo 5: mensagem de commit sugerida** (somente se autorizado): `feat(figma): add multi-collection variable modes and round-trip persistence`

---

### Tarefa 2: Propriedades nativas de componente Figma (`VARIANT`, `BOOLEAN`, `TEXT`, `INSTANCE_SWAP`)

**Arquivos:**
- Modificar: `src-tauri/src/figma/parser.rs`, `src-tauri/src/figma/roundtrip/variants/mod.rs`, `src-tauri/src/editor/ops.rs`, `src-tauri/src/editor/components.rs`, `src-tauri/src/code_connect/mod.rs`, `src-tauri/src/figma/ir.rs`, `src-tauri/src/mcp_server/context.rs`, `src-tauri/src/lib.rs`, `src/types/index.ts`, `src/lib/tauri.ts`, `tests/studio/tauri.mjs`.

**Interfaces:**
- Consome: `FigNode`, `InstanceRef`, `ComponentSetInfo`, `switch_instance_variant`, `roundtrip/variants/mod.rs`.
- Produz:
  ```rust
  // figma/parser.rs
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  #[serde(rename_all = "camelCase")]
  pub struct ComponentPropDef {
      pub id: String,
      pub name: String,        // display name with Figma "#12:3" suffix stripped
      pub prop_type: String,   // "VARIANT" | "BOOLEAN" | "TEXT" | "INSTANCE_SWAP"
      pub default_value: Value,
      #[serde(default)]
      pub preferred_values: Vec<String>,
  }
  // FigNode gains:
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub component_prop_defs: Vec<ComponentPropDef>,
  #[serde(default, skip_serializing_if = "HashMap::is_empty")]
  pub component_prop_refs: HashMap<String, String>,
  // InstanceRef gains:
  #[serde(default, skip_serializing_if = "HashMap::is_empty")]
  pub component_prop_values: HashMap<String, Value>,

  // editor/components.rs -> ComponentSetInfo gains:
  pub prop_defs: Vec<ComponentPropDef>,
  pub fn set_instance_property(
      documents: &mut [ParsedFigDocument],
      doc_idx: usize,
      node_id: &str,
      prop_name: &str,
      value: Value,
  ) -> AppResult<Vec<String>>;

  // editor/ops.rs
  EditorOp::SetInstanceProperty { node_id: String, prop_name: String, value: Value }
  // Tauri IPC: set_instance_property(doc_id, node_id, prop_name, value) -> AppResult<WorkspaceSnapshot>
  ```

- [ ] **Passo 1: escrever testes que falham cobrindo parsing Kiwi, `SetInstanceProperty`, preservação em troca de variante (Foco 2), IR/Code Connect e round-trip**
  Em `src-tauri/src/figma/parser.rs`, `src-tauri/src/editor/components.rs` e `src-tauri/src/figma/roundtrip/variants/tests.rs`:
  ```rust
  #[test]
  fn parses_component_prop_defs_refs_and_assignments_stripping_figma_id_suffix() {
      // Raw Kiwi ComponentSet with BOOLEAN "showLeftIcon#1:2", TEXT "label#1:3", INSTANCE_SWAP "leftIcon#1:4",
      // child componentPropRefs VISIBLE/TEXT_DATA/OVERRIDDEN_SYMBOL_ID, and INSTANCE componentPropAssignments.
      // Assert stripped display names, preserved ids, refs and initial component_prop_values.
  }

  #[test]
  fn variant_switch_preserves_boolean_text_and_icon_instance_swap_through_roundtrip() {
      // Review Focus #2:
      // Instantiate Button(variant=default, size=default) with showLeftIcon=false.
      // Apply set_instance_property: showLeftIcon=true, leftIcon="shadcn:icon/plus", label="Save".
      // Switch variant -> outline -> destructive.
      // Assert icon child visible == true, swapped symbol == plus (16x16), text == "Save",
      // and after serialize_document_to_fig_bytes + reparse, all 3 overrides remain intact.
  }

  #[test]
  fn code_connect_and_implementation_context_respect_component_prop_priority() {
      // fixed_value > override > component_prop_values > variant_properties > default_value
      // Assert boolean disabled=true and swapped icon name appear in build_design_ir and get_implementation_context.
  }
  ```
- [ ] **Passo 2: confirmar falha**
  Rodar: `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib parses_component_prop_defs variant_switch_preserves_boolean code_connect_and_implementation_context_respect`
  Esperado: FAIL.
- [ ] **Passo 3: implementar parser, `set_instance_property`, propagação em troca de variante, round-trip, IR/MCP e IPC**
  - Em `parser.rs`: decodificar `componentPropDefs` (suportando `VARIANT`, `BOOLEAN`, `TEXT`, `INSTANCE_SWAP` e `preferredValues`), `componentPropRefs` (`VISIBLE` → `"visible"`, `TEXT_DATA` → `"characters"`, `OVERRIDDEN_SYMBOL_ID` → `"mainComponent"`), e `componentPropAssignments` em `INSTANCE`.
  - Em `components.rs`: implementar `set_instance_property` resolvendo `prop_def` no mestre/ComponentSet:
    - `BOOLEAN`: alterna `visible` nos descendentes cuja `component_prop_refs["visible"] == def.id` (ou nome correspondente) e recomputa `taffy`.
    - `TEXT`: atualiza `text.characters` nos descendentes de `component_prop_refs["characters"] == def.id` e sincroniza `instance_ref.overrides`.
    - `INSTANCE_SWAP`: localiza o `SYMBOL` alvo (por `component_key` ou `symbol_id`) nos documentos abertos, substitui a sub-instância de `component_prop_refs["mainComponent"] == def.id` preservando `width`/`height` e a cor/token de `strokes[0]` herdada do contexto do botão/alerta/input.
    - Em `switch_instance_variant`: capturar `component_prop_values` antes da troca e reaplicar todas as props `BOOLEAN`/`TEXT`/`INSTANCE_SWAP` sobre a nova variante.
  - Em `roundtrip/variants/mod.rs`: emitir `componentPropDefs` para todos os 4 tipos e manter `componentPropRefs` + overrides de `visible`, `textData` e `overriddenSymbolID` em `symbolOverrides`.
  - Em `code_connect/mod.rs`, `figma/ir.rs` e `mcp_server/context.rs`: resolver `component_prop_values` na prioridade canônica e incluir `componentProps` (com `iconName` resolvido para `INSTANCE_SWAP`) no retorno de `get_implementation_context`.
  - Registrar `set_instance_property` em `lib.rs`, `src/lib/tauri.ts`, `src/types/index.ts` e `tests/studio/tauri.mjs`.
- [ ] **Passo 4: validar**
  Rodar: `pnpm test:figma && cargo test --manifest-path src-tauri/Cargo.toml --locked --lib components code_connect ir && pnpm check:harness`
  Esperado: PASS.
- [ ] **Passo 5: mensagem sugerida**: `feat(figma): support native BOOLEAN, TEXT and INSTANCE_SWAP component properties`

---

### Tarefa 3: Gerador offline `ShadcnUI.ds.fig` (3 páginas, 2 coleções, 32 ícones Lucide e 20 `ComponentSet`s)

**Arquivos:**
- Criar: `src-tauri/src/figma/shadcn_kit/mod.rs`, `src-tauri/src/figma/shadcn_kit/variables.rs`, `src-tauri/src/figma/shadcn_kit/icons.rs`, `src-tauri/src/figma/shadcn_kit/components.rs`, `src-tauri/src/figma/shadcn_kit/templates.rs`.
- Modificar: `src-tauri/src/figma/mod.rs`, `src-tauri/src/workspace/web_app/scheme.rs` (extrair `pub(crate) const SHADCN_SEMANTIC_DEFAULTS` como fonte única de verdade).

**Interfaces:**
- Consome: `package_fig_zip_rich` (`figma/sample.rs`), `ComponentPropDef` (Tarefa 2), `VariableCollection` multi-coleção (Tarefa 1), `SHADCN_SEMANTIC_DEFAULTS` (`web_app/scheme.rs`).
- Produz:
  ```rust
  // figma/shadcn_kit/mod.rs
  pub const SHADCN_THEME_COLLECTION_ID: &str = "10:1";
  pub const SHADCN_STYLE_COLLECTION_ID: &str = "10:2";
  pub const SHADCN_STYLES: [&str; 8] = ["Vega", "Nova", "Maia", "Lyra", "Mira", "Luma", "Sera", "Rhea"];
  pub fn generate_shadcn_design_system_fig() -> AppResult<Vec<u8>>;
  pub fn generate_shadcn_template_screen(
      kind: crate::editor::templates::Layout,
      library_doc: &ParsedFigDocument,
      brand_name: &str,
  ) -> AppResult<ParsedFigDocument>;
  pub fn shadcn_icon_slugs() -> &'static [&'static str]; // 32 slugs
  pub fn shadcn_style_values(style_name: &str) -> Option<ShadcnStyleSpec>;
  ```

- [ ] **Passo 1: escrever testes que falham validando estrutura, variáveis, ícones, 20 `ComponentSet`s, modos e templates**
  Em `src-tauri/src/figma/shadcn_kit/mod.rs` (`#[cfg(test)]`):
  ```rust
  #[test]
  fn shadcn_kit_generates_3_pages_2_collections_32_icons_and_20_component_sets() {
      let bytes = generate_shadcn_design_system_fig().unwrap();
      let (doc, _archive) = parse_fig_bytes_with_archive(&bytes, None, "Biblioteca.ds.fig".into(), DocumentRole::DesignSystem).unwrap();
      assert_eq!(doc.pages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Tokens & Styles", "Icons (Lucide)", "Components"]);
      assert_eq!(doc.variable_collections.len(), 2);
      assert_eq!(doc.variable_collections[0].modes.len(), 2); // Light, Dark
      assert_eq!(doc.variable_collections[1].modes.len(), 8); // Vega..Rhea
      assert!(doc.variables.iter().filter(|v| v.collection_name == "Theme").count() >= 32);
      let icons = &doc.pages[1].children;
      assert_eq!(icons.len(), 32);
      assert!(icons.iter().all(|n| n.node_type == "SYMBOL" && !n.vector_paths.is_empty()));
      let sets = list_component_sets(&[doc.clone()]);
      assert_eq!(sets.len(), 20);
      let button = sets.iter().find(|s| s.set_name == "Button").unwrap();
      assert_eq!(button.variants.len(), 24); // 6 variants x 4 sizes
      assert!(button.prop_defs.iter().any(|p| p.name == "showLeftIcon" && p.prop_type == "BOOLEAN"));
      assert!(button.prop_defs.iter().any(|p| p.name == "leftIcon" && p.prop_type == "INSTANCE_SWAP"));
  }

  #[test]
  fn shadcn_template_screens_resolve_100_percent_against_library_and_switch_modes() {
      // Generate library + Login/Dashboard/Checkout screens, resolve_cross_file_references.
      // Assert every INSTANCE resolves as "cross_file_ds".
      // Switch Theme -> Light and Style -> Lyra: assert background becomes #FFFFFF, corner_radius == 0.0, font == "JetBrains Mono".
      // Round-trip save & reparse both files without error.
  }
  ```
- [ ] **Passo 2: confirmar falha**
  Rodar: `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib shadcn_kit`
  Esperado: FAIL.
- [ ] **Passo 3: implementar `shadcn_kit/{mod,variables,icons,components,templates}.rs`**
  - `variables.rs`: gerar coleção `Theme` (`Light` / `Dark`) a partir de `SHADCN_SEMANTIC_DEFAULTS` (32 tokens `color/*`) e coleção `Style` (`Vega`, `Nova`, `Maia`, `Lyra`, `Mira`, `Luma`, `Sera`, `Rhea`) com os valores exatos da seção 5.3 da spec (`radius/control`, `radius/card`, `radius/badge`, `spacing/control-x`, `spacing/control-y`, `spacing/card`, `spacing/gap`, `size/control-sm`, `size/control-md`, `size/control-lg`, `font/sans`).
  - `icons.rs`: definir os 32 ícones Lucide em paths SVG 24×24 normalizados para `SYMBOL` 16×16 (`is_stroke: true`, `strokeWeight: 1.75`, `strokeCap: "ROUND"`, `strokeJoin: "ROUND"`, `componentKey: "shadcn:icon/<slug>"`, stroke vinculado a `color/foreground`).
  - `components.rs`: construir os 20 `COMPONENT_SET`s da tabela da seção 5.3 (`Button`, `Badge`, `Avatar`, `Input`, `Textarea`, `Label`, `Checkbox`, `Switch`, `Select`, `Card`, `Tabs`, `Separator`, `SidebarNavItem`, `Table`, `Skeleton`, `Alert`, `Progress`, `Dialog`, `DropdownMenu`, `Tooltip`), todos com Auto Layout, tokens semânticos em `fills`/`strokes`/`bound_variables` e `componentPropDefs`/`componentPropRefs`.
  - `templates.rs`: construir `Login`, `Painel` e `Checkout` usando instâncias reais via `instantiate_symbol_in_doc` + `switch_instance_variant` + `set_instance_property`, frame raiz com Auto Layout e `active_modes` inicial `Theme=Dark`, `Style=Vega`.
- [ ] **Passo 4: rodar testes e validar**
  Rodar: `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib shadcn_kit scheme && pnpm test:figma`
  Esperado: PASS.
- [ ] **Passo 5: mensagem sugerida**: `feat(figma): generate offline ShadcnUI.ds.fig kit with 20 components, 32 Lucide icons and 8 styles`

---

### Tarefa 4: Perfil `shadcn-ui` completo, 20 componentes `.tsx` idiomáticos no template web e criação de projetos com `Biblioteca.ds.fig`

**Arquivos:**
- Criar em `src-tauri/templates/web/stacks/shadcn/src/components/ui/`: `avatar.tsx`, `checkbox.tsx`, `dialog.tsx`, `dropdown-menu.tsx`, `progress.tsx`, `select.tsx`, `separator.tsx`, `sidebar.tsx`, `skeleton.tsx`, `switch.tsx`, `table.tsx`, `tabs.tsx`, `textarea.tsx`, `tooltip.tsx`.
- Modificar: `src-tauri/templates/web/stacks/shadcn/src/components/ui/card.tsx` (adicionar `CardFooter`), `src-tauri/templates/web/stacks/shadcn/components.json` (já contém `"iconLibrary": "lucide"` de `b0e2946`; validar compatibilidade do campo `"style"` com `npm run shadcn -- add @shadcn/login-01 --dry-run --yes`), `src-tauri/src/design_systems/mod.rs` (preservando `agent_toolkit: None`), `src-tauri/src/workspace/project.rs`, `src-tauri/src/workspace/web_app/tests.rs`, `src-tauri/src/lib.rs`, `src/types/index.ts`, `src/lib/tauri.ts`, `tests/studio/tauri.mjs`.

**Interfaces:**
- Consome: `generate_shadcn_design_system_fig`, `generate_shadcn_template_screen`, `SHADCN_SEMANTIC_DEFAULTS` (Tarefa 3).
- Produz:
  - Perfil embutido `shadcn-ui` com 32 `reference_tokens` (com `mode_values` `Light`/`Dark`), 20 `catalog_components` e 20 `code_connect.entries` (`shadcn:*`).
  - Comando Tauri `attach_shadcn_library() -> AppResult<WorkspaceSnapshot>` (adiciona `Biblioteca.ds.fig` ao workspace aberto e, se houver pasta de projeto sem `Biblioteca.ds.fig`, grava atomicamente sem sobrescrever arquivo existente).

- [ ] **Passo 1: escrever testes que falham cobrindo perfil 20/32, criação de projeto com `Biblioteca.ds.fig` e `attach_shadcn_library`**
  Em `src-tauri/src/design_systems/mod.rs`, `src-tauri/src/workspace/project.rs` e `src-tauri/src/workspace/web_app/tests.rs`:
  ```rust
  #[test]
  fn shadcn_profile_ships_20_components_and_32_semantic_tokens_with_light_dark_modes() {
      let ds = DesignSystemStore::with_builtin_presets().set_active("shadcn-ui").unwrap().clone();
      assert_eq!(ds.catalog_components.len(), 20);
      assert!(ds.code_connect.entries.len() >= 20);
      assert!(ds.reference_tokens.len() >= 33); // 32 color tokens + --radius
      assert!(ds.reference_tokens.iter().find(|t| t.css_var == "--primary").unwrap().mode_values.contains_key("Light"));
  }

  #[test]
  fn creating_a_shadcn_project_writes_biblioteca_ds_fig_and_resolves_template_instances() {
      // Create blank and template(Login/Dashboard/Checkout) projects with profileId="shadcn-ui".
      // Assert Biblioteca.ds.fig + Telas.fig exist, 2 documents load, Dark mode active,
      // and Login template has 100% Code Connect coverage against shadcn-ui profile.
  }
  ```
- [ ] **Passo 2: confirmar falha**
  Rodar: `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib shadcn_profile_ships creating_a_shadcn_project_writes_biblioteca`
  Esperado: FAIL.
- [ ] **Passo 3: criar os 14 `.tsx` idiomáticos, atualizar `card.tsx`, `components.json`, `preset_shadcn_ui()`, `project.rs` e `attach_shadcn_library`**
  - Todos os 14 `.tsx` novos usam exclusivamente `react`, `radix-ui` (`Avatar`, `Checkbox`, `Dialog`, `DropdownMenu`, `Progress`, `Select`, `Separator`, `Switch`, `Tabs`, `Tooltip`), `class-variance-authority` e `@/lib/utils` — zero alteração em `package.json` ou `package-lock.json`!
  - `sidebar.tsx` exporta `Sidebar` e `SidebarNavItem`; todos os componentes compostos exportam suas subpeças canônicas shadcn e montam limpo em `catalog_check`.
  - Em `design_systems/mod.rs`: atualizar `preset_shadcn_ui()` com os 32 tokens + `--radius`, os 20 `catalog_components` e os 20 `code_connect.entries` usando chaves `shadcn:*` e `slots` corretos (ex.: `DialogContent`/`DialogHeader`/`DialogTitle`/`DialogFooter`, `TabsList`/`TabsTrigger`/`TabsContent`, etc.). Atualizar `DesignSystemStore::load_from_path` para que projetos existentes sem edições customizadas no perfil embutido não fiquem presos nos 5 itens antigos, preservando edições do usuário.
  - Em `workspace/project.rs`: quando `ds.id == "shadcn-ui"` nos modos `Blank` e `Template`, gerar `Biblioteca.ds.fig` com `generate_shadcn_design_system_fig()` e usar `generate_shadcn_template_screen` nos templates `Login`, `Dashboard`, `Checkout`.
  - Registrar `attach_shadcn_library` em `lib.rs`, `src/lib/tauri.ts` e `tests/studio/tauri.mjs`.
- [ ] **Passo 4: validar (incluindo compilação real do template web)**
  Rodar: `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib design_systems workspace::project workspace::web_app && pnpm check:harness`
  E rodar `pnpm test:template` (instala `npm install`, roda `tsc -b && vite build` e abre no Playwright com todos os 20 componentes!).
  Esperado: PASS.
- [ ] **Passo 5: mensagem sugerida**: `feat(projects): ship 20 idiomatic shadcn/ui template components and Biblioteca.ds.fig`

---

### Tarefa 5: Motor de temas dinâmicos (`tweakcn` + `shadcn/ui Create`) e exportação `@theme inline`

**Arquivos:**
- Criar: `src-tauri/src/design_systems/shadcn_theme.rs`.
- Modificar: `src-tauri/src/workspace/web_app/color.rs` (promover `Color`, `to_hex`, `to_rgba` para `pub(crate)`), `src-tauri/src/design_systems/mod.rs`, `src-tauri/src/figma/tokens.rs`, `src-tauri/src/lib.rs`, `src/types/index.ts`, `src/lib/tauri.ts`, `tests/studio/tauri.mjs`.

**Interfaces:**
- Consome: `Color::parse` / `contrast` (`web_app/color.rs`), `EditorOp::UpdateDocumentVariables` / `SetCollectionMode` (Tarefa 1), `SHADCN_STYLES` (Tarefa 3), `write_scoped_file` (`acp/files.rs`).
- Produz:
  ```rust
  // design_systems/shadcn_theme.rs
  #[derive(Debug, Clone, Serialize, Deserialize)]
  #[serde(rename_all = "camelCase")]
  pub struct ShadcnThemeInput {
      pub css: Option<String>,               // tweakcn / shadcn CSS
      pub preset_text: Option<String>,       // shadcn/ui Create URL or flags (parsed offline)
      pub style: Option<String>,             // vega | nova | maia | lyra | mira | luma | sera | rhea
      pub base_color: Option<String>,        // zinc | neutral | slate | stone | gray
      pub accent_theme: Option<String>,      // default | blue | emerald | violet | rose | orange | amber | green | red | yellow
      pub radius: Option<String>,            // 0 | 0.3rem | 0.5rem | 0.625rem | 0.75rem | 1rem
      pub icon_library: Option<String>,      // lucide | tabler | hugeicons | phosphor | remixicon
      pub base: Option<String>,              // radix | base
      pub active_color_mode: Option<String>, // "light" | "dark"
      #[serde(default)]
      pub sync_to_code: bool,
  }
  #[derive(Debug, Clone, Serialize, Deserialize)]
  #[serde(rename_all = "camelCase")]
  pub struct ShadcnThemePreview {
      pub style: String,
      pub icon_library: Option<String>,
      pub base: Option<String>,
      pub radius: Option<String>,
      pub light_tokens: BTreeMap<String, String>,
      pub dark_tokens: BTreeMap<String, String>,
      pub contrast_warnings: Vec<String>,
      pub base_mismatch_warning: Option<String>,
      pub ignored_tokens: Vec<String>,
  }
  pub fn preview_theme(ws: &WorkspaceState, input: &ShadcnThemeInput) -> AppResult<ShadcnThemePreview>;
  pub fn apply_theme_to_workspace(ws: &mut WorkspaceState, input: &ShadcnThemeInput, allow_disk_sync: bool) -> AppResult<ShadcnThemePreview>;

  // figma/tokens.rs -> TokenExportBundle gains:
  pub shadcn_css: String,

  // Tauri IPC:
  // preview_shadcn_theme(input: ShadcnThemeInput) -> AppResult<ShadcnThemePreview>
  // apply_shadcn_theme(input: ShadcnThemeInput) -> AppResult<ApplyShadcnThemeResult> // { workspace, preview, syncedFiles }
  ```

- [ ] **Passo 1: escrever testes que falham cobrindo parsing OKLCH/HSL/HEX do `tweakcn`, entradas hostis (Foco 3), presets `shadcn Create`, sincronização 1:1 de `theme.css` + `index.html` + `components.json` e guarda de `base`**
  Em `src-tauri/src/design_systems/shadcn_theme.rs` (`#[cfg(test)]`) e `src-tauri/src/figma/tokens.rs`:
  ```rust
  #[test]
  fn parses_tweakcn_oklch_css_and_rejects_hostile_rules() {
      // Review Focus #3:
      // Valid tweakcn `:root` + `.dark` OKLCH block parses all semantic colors and `--radius: 0.625rem`.
      // Hostile CSS (`url(https://x)`, `@import`, `body { display: none }`, `*/ </style>`, >256 KiB) returns Err without mutating workspace.
  }

  #[test]
  fn explicit_code_sync_writes_exact_colors_surfaces_wcag_warnings_and_toggles_html_dark_class() {
      // Review Focus #3:
      // Light theme with standard shadcn `--input: #e4e4e7` on `#ffffff` (contrast 1.26:1):
      // preview.contrast_warnings mentions "--input",
      // apply with sync_to_code=true writes EXACT `--input: #e4e4e7;` into `:root` of src/styles/theme.css (no @theme inline duplication),
      // removes `dark` from `<html class="dark">` in index.html preserving lang/other attrs,
      // writes `"style": "radix-nova"` and `"iconLibrary": "tabler"` in components.json preserving `registries`.
  }

  #[test]
  fn base_ui_selection_on_radix_project_warns_and_does_not_corrupt_local_components_json() {
      // Repo has local radix-ui button.tsx; input asks base="base" + sync_to_code=true.
      // Assert preview.base_mismatch_warning.is_some() and components.json keeps radix base.
  }

  #[test]
  fn apply_theme_works_on_imported_fig_without_shadcn_library_and_supports_undo() {
      // Doc with only Telas.fig (no Biblioteca.ds.fig) injects Theme/Style collections and updates frames;
      // imported doc with aliased semantic vars updates semantic mode values leaving primitive palette intact; Undo restores both.
  }

  #[test]
  fn token_export_bundle_emits_tweakcn_compatible_shadcn_css_with_theme_inline() {
      // Assert bundle.shadcn_css contains `:root {`, `.dark {`, and `@theme inline { --color-background: var(--background);`.
  }
  ```
- [ ] **Passo 2: confirmar falha**
  Rodar: `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib shadcn_theme token_export_bundle_emits_tweakcn`
  Esperado: FAIL.
- [ ] **Passo 3: implementar `color.rs` helpers, `shadcn_theme.rs`, `tokens.rs` (`shadcn_css`) e IPC**
  - Em `web_app/color.rs`: adicionar `pub(crate) fn to_rgba(self) -> RgbaColor` e `pub(crate) fn to_hex(self) -> String` (aplicando transferência linear → sRGB correta).
  - Em `shadcn_theme.rs`:
    - Parser seguro de CSS (máx. 256 KiB): aceita apenas blocos `:root`, `.dark`, `@layer base { :root ... .dark ... }` e `@theme inline`; valida cada nome (`^--[a-z0-9-]+$`) e valor (cor via `Color::parse` ou dimensão `px`/`rem`); qualquer regra fora desses blocos ou valor com `url(`/`@import`/`<` falha com `AppError::InvalidInput`.
    - Tabelas das 5 paletas base (`zinc`, `neutral`, `slate`, `stone`, `gray`) e 10 acentos (`default`, `blue`, `emerald`, `violet`, `rose`, `orange`, `amber`, `green`, `red`, `yellow`) para Light e Dark, mais regra `Lyra` travando raio `0`.
    - Em `apply_theme_to_workspace`: aplica `UpdateDocumentVariables` + `SetCollectionMode` via `execute_in_workspace` (propagando `VariableChange` para todas as telas abertas), atualiza `reference_tokens` do perfil ativo e grava `.figmify/design-systems.json`. Apenas quando `allow_disk_sync && input.sync_to_code`: grava `src/styles/theme.css` (`:root` + `.dark` exatos + `--brand`/`--brand-foreground`), ajusta apenas `dark` na tag `<html>` de `index.html` (se for app Figmify), e atualiza `"style": "<base>-<estilo>"` + `"iconLibrary"` em `components.json` respeitando a guarda de `base` (detectando `radix-ui` local).
  - Em `figma/tokens.rs`: gerar `shadcn_css` com `:root`, `.dark` e `@theme inline`.
  - Registrar `preview_shadcn_theme` e `apply_shadcn_theme` (respeitando `state.reserve_turn()` quando `sync_to_code == true`!) em `lib.rs`, `src/lib/tauri.ts`, `src/types/index.ts` e `tests/studio/tauri.mjs`.
- [ ] **Passo 4: validar**
  Rodar: `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib shadcn_theme figma::tokens workspace::web_app && pnpm check:harness`
  Esperado: PASS.
- [ ] **Passo 5: mensagem sugerida**: `feat(design-systems): add tweakcn and shadcn/ui Create theme import, preview and 1:1 Code sync`

---

### Tarefa 6: Auto-pareamento e diagnóstico de kits `.fig` da comunidade (Obra, shadcncraft, Pietro Schirano, Sitsiilia Bergmann)

**Arquivos:**
- Criar: `src-tauri/src/code_connect/shadcn_match.rs`.
- Modificar: `src-tauri/src/code_connect/mod.rs`, `src-tauri/src/figma/ir.rs`, `src-tauri/src/mcp_server/context.rs`, `src-tauri/src/lib.rs`, `src/types/index.ts`, `src/design-system/CodeConnectView.tsx`.

**Interfaces:**
- Consome: `CodeConnectRegistry`, `ScannedComponent`, `ComponentPropDef` (Tarefa 2).
- Produz:
  ```rust
  // code_connect/shadcn_match.rs
  #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(rename_all = "camelCase")]
  pub struct UnmappedHint {
      pub suggested_kind: String,        // "obra_custom" | "shadcn_registry_item"
      pub suggested_item: Option<String>, // e.g. Some("@shadcn/accordion")
      pub note: String,
  }
  pub fn normalize_shadcn_figma_name(raw_name: &str) -> Option<String>; // None for "OC / ..."
  pub fn classify_unmapped_shadcn_instance(figma_name: &str) -> Option<UnmappedHint>;
  pub fn discover_shadcn_entries(
      documents: &[ParsedFigDocument],
      existing: &CodeConnectRegistry,
      confirmed_components: &[ScannedComponent],
  ) -> Vec<CodeConnectEntry>;

  // figma/ir.rs -> UnmappedComponentReport gains:
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub suggested_kind: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub suggested_item: Option<String>,
  ```

- [ ] **Passo 1: escrever testes que falham cobrindo Obra (`OC /`), shadcncraft, Pietro Schirano e Sitsiilia Bergmann (Foco 4)**
  Em `src-tauri/src/code_connect/shadcn_match.rs` (`#[cfg(test)]`):
  ```rust
  #[test]
  fn community_kits_auto_discover_confirmed_components_and_separate_obra_custom_and_missing_registry_items() {
      // Review Focus #4:
      // Synthetic .fig with instances:
      // - "Primitives/Button" (Variant=Outline, Size=sm, Disabled=true) -> matches confirmed Button with prop_mappings
      // - "UI / Input" (Placeholder) -> matches confirmed Input
      // - "OC / Timeline" (Obra custom layer) -> NOT auto-mapped; classify_unmapped returns obra_custom
      // - "Overlays / Accordion" (absent from repo & 20 built-ins) -> NOT auto-mapped; classify_unmapped returns shadcn_registry_item "@shadcn/accordion"
      // Existing manual entry for Button is NEVER overwritten.
  }
  ```
- [ ] **Passo 2: confirmar falha**
  Rodar: `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib shadcn_match`
  Esperado: FAIL.
- [ ] **Passo 3: implementar `shadcn_match.rs` e ligar em `auto_discover_code_connect`, `ir.rs`, `context.rs` e `CodeConnectView.tsx`**
  - Em `shadcn_match.rs`: remover prefixos organizacionais (`Primitives/`, `UI/`, `Components/`, `Forms/`, `Inputs/`, `Navigation/`, `Feedback/`, `Overlays/`, `Data Display/`, `shadcn/`, `Base/`), detectar prefixo `OC /` ou `OC/` (case-insensitive) como `obra_custom`, mapear sinônimos de props (`Variant`/`Type`/`Style` → `variant`, `Size` → `size`, `Disabled` → `disabled`, `Checked`/`Selected` → `checked`, `Label`/`Title`/`Text` → `children`, `Placeholder` → `placeholder`) usando apenas props confirmadas em `ScannedComponent.props`.
  - Em `lib.rs` (`auto_discover_code_connect`): quando `active_ds.spec == "shadcn-registry"`, executar `discover_shadcn_entries` contra `repo_scanned_components` + `active_ds.catalog_components` preservando 100% dos vínculos manuais existentes.
  - Em `figma/ir.rs` e `mcp_server/context.rs`: manter `find_match` puro sobre `entries`; preencher `suggested_kind`/`suggested_item` nos relatórios de não mapeados quando o perfil ativo usa `shadcn-registry`.
  - Em `CodeConnectView.tsx`: exibir badge informativo para não mapeados classificados como **Obra Custom (local)** ou **Disponível em `@shadcn/<item>`**.
- [ ] **Passo 4: validar**
  Rodar: `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib code_connect ir mcp_server::context && pnpm build`
  Esperado: PASS.
- [ ] **Passo 5: mensagem sugerida**: `feat(code-connect): support community shadcn Figma kits auto-discovery and Obra OC classification`

---

### Tarefa 7: Evolução do Agente de Código no Modo Figma (`Mode::Design`) e Handoff em `Mode::Code`

**Arquivos:**
- Modificar: `src-tauri/src/editor/compose.rs`, `src-tauri/src/mcp_server/compose.rs`, `src-tauri/src/mcp_server/mod.rs`, `src-tauri/src/mcp_server/context.rs`, `src-tauri/src/mcp_server/tests.rs`, `src-tauri/src/acp/turn.rs`, `src-tauri/src/acp/mock_design.rs`, `src-tauri/src/acp/tests.rs`.

**Interfaces:**
- Consome: `list_component_sets` (Tarefa 2), `apply_collection_mode_to_node` (Tarefa 1), `set_instance_property` (Tarefa 2), `apply_theme_to_workspace` (Tarefa 5), `UnmappedHint` (Tarefa 6).
- Produz:
  - 6 novas ferramentas MCP (schemas planos, **zero `oneOf`**):
    - Leitura (Design + Code): `list_component_sets`, `list_variable_collections`
    - Escrita (somente Design `Access::Canvas`): `instantiate_component`, `set_instance_properties`, `set_collection_mode`, `apply_shadcn_theme` (sempre `allow_disk_sync = false`!)
  - `compose_frame` evoluído: `elements` recursivo (até profundidade 6, teto total de 128 nós), `autoLayout` completo em frames filhos, `fillToken`/`strokeToken`/`radiusToken`/`textToken`, `modes` no frame raiz, e instanciação real de `ComponentSet`/`SYMBOL` da biblioteca aberta com `variantProps`/`componentProps`.

- [ ] **Passo 1: escrever testes que falham cobrindo novas ferramentas MCP, `compose_frame` aninhado, limites/segurança (Foco 5) e prompts ACP**
  Em `src-tauri/src/mcp_server/tests.rs` e `src-tauri/src/acp/tests.rs`:
  ```rust
  #[test]
  fn mcp_design_agent_can_list_sets_compose_nested_shadcn_screen_and_switch_modes_and_props() {
      // Workspace with ShadcnUI.ds.fig + blank screen:
      // 1. list_component_sets returns Button with variant/size + showLeftIcon/leftIcon.
      // 2. list_variable_collections returns Theme(Light/Dark) and Style(Vega..Rhea).
      // 3. compose_frame with nested FRAME (VERTICAL Auto Layout, fillToken="color/card", strokeToken="color/border")
      //    containing Button(variantProps={"variant":"outline","size":"sm"}, componentProps={"showLeftIcon":true,"leftIcon":"shadcn:icon/plus","label":"Novo"})
      //    creates real cross_file_ds INSTANCE with resolved tokens and taffy layout.
      // 4. set_collection_mode(Style -> Lyra) and set_instance_properties work undoably with "Agente: ..." label.
  }

  #[test]
  fn mcp_enforces_canvas_only_theme_depth_128_limit_no_oneof_and_code_readonly_isolation() {
      // Review Focus #5:
      // - apply_shadcn_theme in Design with syncToCode=true NEVER writes theme.css or components.json on disk.
      // - compose_frame with 129 recursive nodes OR nesting depth 7 fails cleanly leaving document untouched.
      // - Every MCP tool schema has zero "oneOf" keys anywhere in JSON.
      // - On Code read-only bridge, all 4 new write tools fail while list_component_sets & list_variable_collections succeed.
  }

  #[test]
  fn design_and_code_prompts_expose_shadcn_library_guidance_and_active_modes() {
      // Mode::Design with shadcn-ui mentions list_component_sets, list_variable_collections, get_shadcn_context, semantic tokens.
      // get_implementation_context exposes activeModes + componentProps + icon name for Mode::Code.
  }
  ```
- [ ] **Passo 2: confirmar falha**
  Rodar: `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib mcp_design_agent_can_list_sets mcp_enforces_canvas_only_theme design_and_code_prompts_expose_shadcn`
  Esperado: FAIL.
- [ ] **Passo 3: implementar `compose.rs`, ferramentas MCP, `turn.rs` e `mock_design.rs`**
  - Em `editor/compose.rs`: suportar `children`/`elements` recursivos em `FRAME` com contador global `total_nodes <= 128` e `depth <= 6`; resolver `fillToken`/`strokeToken`/`radiusToken`/`textToken` a partir das variáveis dos documentos abertos + perfil ativo; quando `componentName`/`componentKey` encontrar `ComponentSet`/`SYMBOL` nos documentos abertos, gerar instanciação real (`instantiate_symbol_in_doc` + `switch_instance_variant` + `set_instance_property` integrados na transação); manter fallback `InsertDsComponent` quando não houver biblioteca aberta.
  - Em `mcp_server/mod.rs` e `compose.rs`: adicionar os 6 schemas (verificando ausência total de `oneOf` e presença de `additionalProperties: { type: "string" }` ou `{}` onde aplicável) e despacho com `allow_disk_sync = false` em `apply_shadcn_theme`.
  - Em `mcp_server/context.rs` e `figma/ir.rs`: expor `activeModes` (mapa `collectionName -> modeName`) e `componentProps` resolvidos.
  - Em `acp/turn.rs`: enriquecer o prompt de `Mode::Design` quando o DS ativo for shadcn (`uses_registry(ws)`).
  - Em `acp/mock_design.rs`: quando o DS ativo for `shadcn-ui` com biblioteca aberta, compor prévia com instâncias reais e tokens semânticos.
- [ ] **Passo 4: rodar testes (incluindo ponte loopback `--ignored`)**
  Rodar: `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib mcp_server acp && cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored`
  Esperado: PASS.
- [ ] **Passo 5: mensagem sugerida**: `feat(mcp): add shadcn library, multi-mode, component props and nested compose_frame tools for Design agent`

---

### Tarefa 8: UI do Canvas — Aba Assets com `ComponentSet`s reais, Inspetor com `BOOLEAN`/`TEXT`/`INSTANCE_SWAP` e Seletores Multi-Coleção

**Arquivos:**
- Criar: `src/lib/shadcnAssets.ts`, `src/editor/InstancePropsEditor.tsx`, `tests/shadcnAssets.test.mjs`.
- Modificar: `src/editor/LayerTree.tsx`, `src/editor/CanvasViewport.tsx`, `src/editor/DesignEditorPanel.tsx`, `src/editor/InspectorPanel.tsx`, `src/App.tsx`, `tests/studio/tauri.mjs`.

**Interfaces:**
- Consome: `WorkspaceSnapshot.variableCollections`, `ComponentSetInfo.propDefs`, `api.instantiateComponent`, `api.applyCollectionMode`, `api.setInstanceProperty`, `api.attachShadcnLibrary` (Tarefas 1–4).
- Produz:
  - `src/lib/shadcnAssets.ts` (puro para Node strip-types): `groupLibraryComponentSets(sets: ComponentSetInfo[], query: string): AssetGroup[]` e `collectSwappableIcons(documents: ParsedFigDocument[], preferredKeys?: string[]): SwappableSymbolOption[]`.
  - `InstancePropsEditor({ node, componentSets, documents, onSwitchVariant, onSetInstanceProperty })` renderizando selects de `VARIANT`, switches de `BOOLEAN`, campos de `TEXT` e seletor visual de ícones SVG para `INSTANCE_SWAP`.
  - Drag-and-drop na aba **Assets** carregando `application/x-figmify-library-symbol` (`{ symbolDocId, symbolNodeId, name }`) que chama `api.instantiateComponent` nas coordenadas exatas do drop no `CanvasViewport.tsx`.
  - Seletores por `VariableCollection` na barra do frame (`CanvasViewport.tsx`) e no Inspetor (`DesignEditorPanel.tsx`).

- [ ] **Passo 1: escrever testes unitários de categorização/resolução de Assets e atualizar handlers de mock IPC em `tests/studio/tauri.mjs`**
  Criar/atualizar teste em `tests/shadcnAssets.test.mjs` validando agrupamento de `ComponentSet`s por categoria (*Ações*, *Formulários*, *Estrutura*, *Feedback*, *Ícones*), filtro de busca e resolução de ícones elegíveis para `INSTANCE_SWAP`.
- [ ] **Passo 2: confirmar falha**
  Rodar: `node --experimental-strip-types --test tests/shadcnAssets.test.mjs`
  Esperado: FAIL.
- [ ] **Passo 3: implementar `src/lib/shadcnAssets.ts` (puro para Node strip-types), `InstancePropsEditor.tsx` e integrar em `LayerTree.tsx`, `CanvasViewport.tsx`, `DesignEditorPanel.tsx`, `InspectorPanel.tsx`, `App.tsx`**
  - `LayerTree.tsx`: exibir **Biblioteca do Projeto (`.ds.fig`)** por categoria com contador de variantes, botão `+` e drag real para o Canvas; quando `activeDesignSystem?.id === "shadcn-ui"` e não houver documento `design_system` aberto, exibir cartão **"Adicionar biblioteca shadcn/ui"** acionando `api.attachShadcnLibrary()`.
  - `CanvasViewport.tsx`: aceitar `application/x-figmify-library-symbol` no `handleAssetDrop` chamando `onInstantiateComponentAt(symbolDocId, symbolNodeId, parentId, localX, localY)`; exibir um seletor por coleção em `variableCollections` (com fallback para `availableModes` quando não houver coleções nativas).
  - `DesignEditorPanel.tsx`: substituir o bloco simples de variantes por `InstancePropsEditor` e listar seletores por `variableCollections`.
- [ ] **Passo 4: validar build e testes TS**
  Rodar: `pnpm test && pnpm build`
  Esperado: PASS.
- [ ] **Passo 5: mensagem sugerida**: `feat(editor): wire real library Assets, native component properties and multi-collection modes in Canvas`

---

### Tarefa 9: UI de Tema shadcn (`tweakcn` + `shadcn/ui Create`) e Exportação `@theme inline` em Tokens

**Arquivos:**
- Criar: `src/lib/shadcnTheme.ts`, `src/design-system/ShadcnThemeDialog.tsx`, `tests/shadcnTheme.test.mjs`.
- Modificar: `src/editor/CanvasViewport.tsx`, `src/editor/DesignEditorPanel.tsx`, `src/design-system/TokensView.tsx`, `src/App.tsx`, `tests/studio/tauri.mjs`.

**Interfaces:**
- Consome: `api.previewShadcnTheme`, `api.applyShadcnTheme`, `TokenExportBundle.shadcnCss` (Tarefa 5).
- Produz:
  - `src/lib/shadcnTheme.ts` (puro para Node strip-types): `SHADCN_STYLE_OPTIONS`, `SHADCN_BASE_COLORS`, `SHADCN_ACCENT_THEMES`, `SHADCN_RADIUS_OPTIONS`, `SHADCN_ICON_LIBRARIES`, `defaultSyncToCode(hasRepo: boolean, isFigmifyApp: boolean): boolean` e `buildThemeInput(draft): ShadcnThemeInput`.
  - `ShadcnThemeDialog({ open, onClose, activeDesignSystem, detectedShadcn, hasRepo, currentColorMode, onApplied })` com abas **Presets (`shadcn/ui Create`)** e **Importar `tweakcn` CSS**, prévia ao vivo Light/Dark, alertas WCAG, aviso de `base` mismatch, checkbox explícita **Sincronizar com o código do projeto** (`src/styles/theme.css`, `index.html`, `components.json`) e botão **Copiar CSS (`tweakcn` / Tailwind v4)**.

- [ ] **Passo 1: escrever teste unitário em `tests/shadcnTheme.test.mjs` e atualizar `tests/studio/tauri.mjs`**
  Testar que `Lyra` bloqueia raio diferente de `0` na montagem de `buildThemeInput`, que `defaultSyncToCode` retorna `false` em repositórios externos, e registrar handlers completos de `preview_shadcn_theme`, `apply_shadcn_theme` e `shadcnCss` em `tests/studio/tauri.mjs` (sem catch-all silencioso).
- [ ] **Passo 2: confirmar falha do teste unitário**
  Rodar: `node --experimental-strip-types --test tests/shadcnTheme.test.mjs`
  Esperado: FAIL.
- [ ] **Passo 3: implementar `src/lib/shadcnTheme.ts`, `ShadcnThemeDialog.tsx` e conectar os gatilhos**
  - Botão compacto **Tema shadcn** na barra do frame (`CanvasViewport.tsx`), no Inspetor (`DesignEditorPanel.tsx`) e no cabeçalho de `TokensView.tsx` quando `activeDesignSystem?.spec === "shadcn-registry"`.
  - Em `TokensView.tsx`: adicionar formato **shadcn / tweakcn (`@theme inline`)** na seleção de exportação/cópia usando `bundle.shadcnCss`.
  - Diálogo segue acessibilidade de `src/AGENTS.md` (labels em português do Brasil, foco no fechamento, cancelar não muta estado, `role="alert"` em erros e avisos WCAG).
- [ ] **Passo 4: validar build e testes**
  Rodar: `pnpm test && pnpm build`
  Esperado: PASS.
- [ ] **Passo 5: mensagem sugerida**: `feat(design-system): add Tema shadcn dialog for shadcn/ui Create presets and tweakcn CSS`

---

### Tarefa 10: Testes E2E do Studio, Documentação e Validação Completa

**Arquivos:**
- Criar: `tests/studio/shadcn-canvas.spec.mjs`.
- Modificar: `docs/guia-de-uso.md`, `docs/code-e-agente.md`, `docs/product-decisions.md`, `src-tauri/src/figma/AGENTS.md`, `src-tauri/src/editor/AGENTS.md`, `src-tauri/src/design_systems/AGENTS.md`, `src-tauri/src/code_connect/AGENTS.md`, `src-tauri/src/mcp_server/AGENTS.md`, `src/editor/AGENTS.md`, `src/design-system/AGENTS.md`.

**Interfaces:**
- Consome: toda a UI e IPC das Tarefas 1–9.
- Produz: suíte Playwright cobrindo os fluxos completos no Chromium em `1100×700` e `1440×900` + documentação atualizada.

- [ ] **Passo 1: escrever `tests/studio/shadcn-canvas.spec.mjs`**
  Cobrir:
  1. Abrir projeto shadcn com `Biblioteca.ds.fig`: aba **Assets** mostra categorias e `Button` (24 variantes); clicar `+` chama `instantiate_component` real.
  2. Selecionar instância de `Button`: alternar `variant` (`outline`), ativar switch `BOOLEAN` (`showLeftIcon`), abrir seletor `INSTANCE_SWAP` e escolher ícone `plus`, editar `TEXT` (`label`).
  3. Alternar simultaneamente seletores multi-coleção `Theme` (`Light`) e `Style` (`Lyra`) na barra do frame.
  4. Abrir **Tema shadcn**, colar CSS do `tweakcn`, conferir prévia e alerta WCAG, testar **Cancelar** (sem mutar) e depois **Aplicar tema** (atualizando o Canvas).
- [ ] **Passo 2: atualizar documentação e `AGENTS.md` locais**
  - Atualizar `docs/guia-de-uso.md`, `docs/code-e-agente.md` e `docs/product-decisions.md` (registrar contrato de sincronização explícita 1:1 de tema shadcn e coleções múltiplas de variáveis).
  - Atualizar os mapas de arquivos nos `AGENTS.md` locais para refletir `shadcn_kit/`, `shadcn_theme.rs`, `shadcn_match.rs`, `InstancePropsEditor.tsx` e `ShadcnThemeDialog.tsx`.
- [ ] **Passo 3: executar validação completa da entrega**
  ```bash
  pnpm check:harness
  pnpm test:ci
  pnpm test:figma
  cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored
  pnpm test:template
  ```
  (Se `uv` estiver disponível: `pnpm lint:semgrep`.)
  Esperado: 100% PASS, zero regressões.
- [ ] **Passo 4: mensagem sugerida**: `test(studio): add shadcn Canvas E2E suite and update docs`
