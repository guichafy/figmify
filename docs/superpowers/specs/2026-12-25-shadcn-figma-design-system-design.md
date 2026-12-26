# Design System shadcn/ui nativo no Figma (Canvas, Variáveis, Temas e Agente)

- **Data:** 25/12/2026
- **Situação:** rascunho em revisão para aprovação.
- **Worktree / Branch:** `.worktrees/shadcn-figma-ds` (`feat/shadcn-figma-ds`, sincronizada com `main` `b0e2946`).
- **Abordagem escolhida:** Abordagem A — Motor Figma unificado (variáveis multi-coleção + propriedades nativas de componente) + gerador declarativo de `ShadcnUI.ds.fig` em Rust.

O que está marcado com **(proposta)** representa decisão de engenharia sugerida por mim para revisão na aprovação deste documento.

---

## 1. Intenção e Porquê

Hoje, o Figmify possui suporte maduro ao `shadcn/ui` no modo **Code** (`components.json`, registries, MCP shadcn, 32 variáveis semânticas com verificação de contraste WCAG em `src-tauri/src/workspace/web_app/scheme.rs`), mas o modo **Canvas (Figma)** ainda trata `shadcn/ui` com apenas 5 componentes genéricos ligados a chaves herdadas do Acme (`acme-ds:*`), 6 tokens fixos no modo escuro, nenhuma biblioteca `.ds.fig` própria e inserção de caixas sintéticas sem variantes reais.

O objetivo deste projeto é permitir que o usuário **prototipe facilmente no modo Canvas** usando uma biblioteca `shadcn/ui` real — com variáveis nativas, estilos, temas, variantes e ícones — tanto por manipulação direta (arrastar de **Assets**, ajustar propriedades no Inspetor, alternar modos) quanto em colaboração com o **agente de código no modo Figma (`Mode::Design`)**, acelerando a criação de experiências que se convertem em código React + Tailwind v4 + `shadcn/ui` limpo e fiel em **Code**.

### O que trazemos das quatro referências de Figma shadcn/ui

| Referência | Princípios incorporados no Figmify |
| --- | --- |
| **Sitsiilia Bergmann** (*shadcn/ui components*) | Arquitetura modular limpa por página/categoria; uso sistemático de propriedades de componente (`VARIANT`, `BOOLEAN`, `TEXT`, `INSTANCE_SWAP`) espelhando estados e props React. |
| **Pietro Schirano** (*shadcn/ui design system*) | Paridade 1:1 rigorosa entre anatomia/variantes/props do componente no Canvas e sua API em `src/components/ui/`. |
| **Obra shadcn/ui Community Edition** (*Obra Studio*) | Pareamento estrito fundo/foreground (`--primary`/`--primary-foreground` etc.), troca não destrutiva de temas/modos, ícones Lucide trocáveis sem desvincular instâncias, páginas claras (*Tokens*, *Icons*, *Components*) e reconhecimento da camada customizada `OC /` em `.fig` importados. |
| **shadcncraft Free Starter Kit** (*shadcncraft*) | Variáveis nativas para todos os **8 estilos oficiais do shadcn/ui** (`Vega`, `Nova`, `Maia`, `Lyra`, `Mira`, `Luma`, `Sera`, `Rhea`), importação/exportação de temas do **tweakcn** e **shadcn/ui Create**, seleção de `iconLibrary` e paridade direta com componentes React. |

---

## 2. Objetivos, Não-Objetivos e Anti-Objetivos

### Objetivos

1. **Motor multi-coleção de variáveis e modos:** suportar múltiplas `VariableCollection`s simultâneas por frame/página (ex.: `Theme` + `Style`), resolvendo cores (`fills`/`strokes`/texto), dimensões (`cornerRadius`, `padding`, `spacing`, `strokeWeight`, `height`) e tipografia (`fontFamily`), com persistência no round-trip `.fig`.
2. **Propriedades nativas de componente Figma:** decodificar, editar, propagar, serializar e expor na IR/Code Connect/MCP os 4 tipos nativos (`VARIANT`, `BOOLEAN`, `TEXT`, `INSTANCE_SWAP`).
3. **Biblioteca nativa `ShadcnUI.ds.fig` (100% offline):** gerar em Rust uma biblioteca `.ds.fig` real ao criar projetos `shadcn/ui` (e permitir adicioná-la a projetos existentes), contendo 3 páginas (*Tokens & Styles*, *Icons — Lucide*, *Components*), 2 coleções de variáveis (32 tokens semânticos `Light`/`Dark` + os 8 estilos shadcn) e 20 `COMPONENT_SET`s essenciais com variantes reais, além de templates iniciais (`Login`, `Painel`, `Checkout`) montados com instâncias dessa biblioteca.
4. **Prototipagem fluida no Canvas:** aba **Assets** instanciando `ComponentSet`s reais com categorias e busca, Inspetor com controles de `VARIANT` + `BOOLEAN` + `TEXT` + `INSTANCE_SWAP` (seletor de ícone), e seletores simultâneos de **Tema** e **Estilo** na barra do frame e no Inspetor.
5. **Temas dinâmicos (`tweakcn` + `shadcn/ui Create`):** importar CSS do `tweakcn` (OKLCH/HSL/RGB/HEX) ou presets do `shadcn/ui Create` para reestilizar as variáveis da biblioteca no Canvas ao vivo, exportar em formato `@theme inline` (`:root` + `.dark`) e sincronizar explicitamente `src/styles/theme.css` e `components.json`.
6. **Compatibilidade com `.fig` da comunidade:** abrir e editar arquivos `.fig` baixados de Obra, shadcncraft, Pietro Schirano e Sitsiilia Bergmann preservando propriedades `BOOLEAN`/`INSTANCE_SWAP` e múltiplas coleções, com auto-mapeamento inteligente de Code Connect (reconhecendo convenções de nomes/variantes e separando a camada customizada `OC /` do Obra).
7. **Evolução do agente de código no modo Figma (`Mode::Design`):** ampliar o servidor MCP e os prompts de Design para listar `ComponentSet`s e coleções de variáveis, instanciar componentes reais com variantes e propriedades, alternar modos por coleção, aplicar temas no Canvas e compor hierarquias aninhadas com Auto Layout e tokens semânticos em `compose_frame`.
8. **Paridade 1:1 com o app gerado em Code:** entregar no template web do perfil `shadcn-ui` (`src-tauri/templates/web/stacks/shadcn/src/components/ui/`) os 20 componentes correspondentes ao perfil embutido, sem quebrar imports nem adicionar dependências npm externas não planejadas.

### Fora do escopo (Não-Objetivos)

- Qualquer chamada à API do Figma ou download automático de arquivos `.fig` externos (Figma continua 100% offline).
- Instalação automática de pacotes npm ao trocar perfil, tema ou `iconLibrary` (instalações continuam explícitas no fluxo de Code / Rodar projeto).
- Editor completo de planilhas arbitrárias de Figma Variables (criar/remover coleções e colunas manuais no Canvas fica para etapa futura; nesta entrega o usuário alterna modos, vincula tokens e importa/edita temas `tweakcn`/`shadcn Create`).
- Gerar embutidos todos os 60+ componentes do ecossistema shadcn no kit nativo: o kit embutido cobre os **20 componentes essenciais** de prototipagem; componentes adicionais continuam acessíveis via MCP/CLI do shadcn em Code ou importando um `.fig` da comunidade.
- Conversão automática de código existente ao trocar o Design System ativo na barra superior (preserva decisão permanente de produto).

### Anti-Objetivos (o que tornaria o resultado ruim)

- Quebrar round-trip lossless de arquivos `.fig` importados ou descartar campos Kiwi desconhecidos em `fazer → desfazer → salvar`.
- Criar instâncias no Canvas como caixas sintéticas `code_connect_only` quando existe um `ComponentSet` real na biblioteca aberta.
- Permitir que o agente em `Mode::Design` escreva arquivos no repositório (inclusive `theme.css` ou `components.json`) ou burle `EditorOp` / limite de 128 camadas.
- Quebrar o invariante de que todo import do catálogo e do Code Connect de um perfil incluído existe no app criado pelo Figmify.
- Quebrar projetos existentes salvos com `activeModeId` singular ou `.figmify/design-systems.json` anterior.
- Aceitar CSS arbitrário ou regras maliciosas ao colar código do `tweakcn` (injeção fora de variáveis CSS válidas ou `url()` externo).

---

## 3. Restrições e Invariantes Preservados

- **Figma 100% offline:** zero `reqwest` ou acesso à rede em `src-tauri/src/figma/`.
- **Pipeline transacional único:** toda mutação de documento no Canvas passa por `EditorOp` + `HistoryStack` + `taffy` (`editor/library.rs`).
- **Separação rígida Canvas vs. Code:** sessões ACP, histórico, permissões e pontes MCP isoladas; `Mode::Design` continua estritamente sem escrita em disco; ferramentas MCP novas seguem higiene de schemas sem `oneOf` (compatibilidade Codex/Claude).
- **Segurança de arquivos:** toda escrita no repositório (`theme.css`, `components.json`, `.figmify/design-systems.json`) passa por `crate::acp::files` (sem symlinks nem travessia) com gravação atômica.
- **Ortogonalidade DS × Variable Modes:** o Active Design System na TopBar define marca, stack, catálogo e regras; Variable Modes (incluindo `Theme` e `Style`) controlam apenas aparência/densidade dentro do DS ativo.
- **Compatibilidade de nomes e fixtures:** nenhum identificador do Figmify nem fixture de teste em `src-tauri/tests/fixtures/` é alterado ou regenerado.

---

## 4. Abordagens Consideradas

| Abordagem | Resumo | Trade-offs |
| --- | --- | --- |
| **A — Motor Figma unificado + gerador declarativo de `ShadcnUI.ds.fig` em Rust *(escolhida)*** | Evolui variáveis multi-coleção e `componentPropDefs` no motor nativo e gera `ShadcnUI.ds.fig` programaticamente em Rust. | **Prós:** 100% offline, revisável em diff, sem binários opacos nem risco de licença, sincronizado automaticamente com `scheme.rs` e `web_app`, mesmo motor atende kit nativo e kits comunitários. **Contras:** exige modelagem geométrica cuidadosa dos 20 componentes em Rust. |
| **B — Arquivo `.ds.fig` binário estático embutido + mesmo motor** | Mantém um `.ds.fig` pronto em `src-tauri/templates/` via `include_bytes!`. | **Prós:** desenho artesanal externo rápido. **Contras:** binário grande e opaco no Git, drift entre `.ds.fig` e `scheme.rs`, questões de licença/redistribuição e difícil parametrização na criação. |
| **C — Componentes sintéticos paramétricos no Canvas + parser só para kits externos** | Evolui `InsertDsComponent` em memória sem gerar `.ds.fig` real. | **Prós:** menor código Kiwi inicial. **Contras:** dois sistemas paralelos, sem mestre editável/propagação live/variantes reais no `.fig`, perde componentes e variáveis ao abrir no Figma Desktop. |

---

## 5. Arquitetura e Comportamento

### 5.1 Motor Multi-Coleção de Variáveis e Modos

#### Modelo de dados (`src-tauri/src/figma/parser.rs`, `src/types/index.ts`)
- `FigNode` mantém `active_mode_id: Option<String>` (compatibilidade retroativa) e adiciona:
  - `active_modes: HashMap<String, String>` (`collection_id -> mode_id`, com `#[serde(default, skip_serializing_if = "HashMap::is_empty")]`).
- `RawFigmaVariable` adiciona `collection_id: String` (com `#[serde(default)]` para compatibilidade com snapshots antigos) para ligar variáveis à sua `VariableCollection` sem ambiguidade mesmo quando duas coleções têm nomes parecidos.
- `bound_variables: HashMap<String, String>` passa a mapear campos normalizados além de `fill` e `stroke`:
  - `cornerRadius`, `paddingTop`, `paddingRight`, `paddingBottom`, `paddingLeft`, `itemSpacing`, `strokeWeight`, `height`, `fontFamily`, `textFill` (mapeados dos campos Kiwi de `variableConsumptionMap`, como `CORNER_RADIUS`, `STACK_SPACING`, `STACK_PADDING_*`, `HEIGHT`, `STROKE_WEIGHT`, `FONT_FAMILY`).
- `WorkspaceSnapshot` mantém `available_modes` (compatibilidade) e adiciona `variable_collections: Vec<WorkspaceVariableCollection>` agrupando coleções por documento/biblioteca com seus modos, `default_mode_id` e contagem de variáveis.

#### Motor de resolução (`src-tauri/src/editor/modes.rs`)
- Nova operação `EditorOp::SetCollectionMode { node_id: String, collection_id: String, mode_id: String }`.
- Resolução em cascata para um nó/subárvore:
  1. Constrói o mapa efetivo `collection_id -> mode_id` herdando do nó raiz e mesclando `active_modes` de descendentes (com fallback para `default_mode_id` da coleção).
  2. Resolve cadeias de `VARIABLE_ALIAS` multi-salto (ex.: coleção semântica `Theme` apontando para coleção primitiva `Tailwind Colors`) no modo ativo de cada coleção, com guarda contra ciclos (profundidade máxima 8).
  3. Atualiza no nó:
     - **Cores:** `fills` (incluindo texto) e `strokes` com `bound_variable` (preservando alpha em overlays translúcidos `< 0.95`).
     - **Dimensões (`FLOAT`):** `corner_radius` (e `corner_radii` se presentes), `auto_layout.spacing`, `padding_top/right/bottom/left`, `stroke_weight` e `height` (quando explicitamente vinculado em `bound_variables`).
     - **Strings (`STRING`):** `text.font_family` (ex.: `Lyra` alternando para `"JetBrains Mono"` e os demais para `"Inter"`).
  4. Recalcula `taffy` (`recompute_document_layouts`) ao fim da transação para que mudanças de densidade/padding/altura entre estilos (`Nova`, `Mira`, `Maia`, `Vega` etc.) reflowem o frame imediatamente sem sobreposição!
- O comando legado `apply_variable_mode(doc_id, node_id, mode_id)` continua operando: descobre qual coleção contém `mode_id` (ou usa a coleção `Theme` / fallback built-in) e delega ao motor multi-coleção.
- Novo `EditorOp::UpdateDocumentVariables` **(proposta)**: atualiza valores de variáveis no documento da biblioteca (`.ds.fig`, ou no documento ativo se não houver biblioteca), gravando snapshot opcional de `variables` / `variable_collections` antes e depois no `HistoryEntry` desse documento. Seguindo o mesmo invariante de propagação unilateral de `editor/library.rs` (`ComponentChange`), uma `VariableChange` propaga automaticamente para os frames abertos nas telas: desfazer na biblioteca reverte biblioteca + telas propagadas; desfazer em uma tela nunca reverte a biblioteca; e `Cmd+Z` no Canvas nunca reverte arquivos já sincronizados em disco (`theme.css` / `components.json`).
- **Comportamento em workspaces sem `ShadcnUI.ds.fig` (proposta):**
  - Se o `.ds.fig` ou documento aberto já possuir variáveis semânticas shadcn (ex.: `.fig` importado do Obra ou shadcncraft), `apply_shadcn_theme` atualiza os valores diretos dos modos nessas variáveis semânticas (preservando coleções primitivas intactas e permitindo Undo integral).
  - Se nenhum documento aberto possuir coleção `Theme`/`Style`, o comando cria/atualiza as coleções `Theme` e `Style` no documento ativo e recalcula os frames abertos, evitando bloquear o fluxo tanto na UI quanto no MCP `Mode::Design`.

#### Persistência no `.fig` (`src-tauri/src/figma/roundtrip/mod.rs`)
- **Documentos novos (sem `archive`):** emitir nós Kiwi `VARIABLE_SET` (com `variableSetModes`) e `VARIABLE` (com `variableSetID`, `variableResolvedType`, `variableDataValues`) a partir de `doc.variable_collections` e `doc.variables`, normalizados por `compat.rs`.
- **Documentos com `archive` (round-trip lossless):** preservar todas as variáveis intocadas e patchear apenas os `NodeChange`s de `VARIABLE` cujo ID está em `mutated_variable_ids` (mantendo o `RawFigArchive` fiel ao Figma Desktop).
- Serializar `variableConsumptionMap` para vínculos numéricos/string em nós novos ou mutados (usando o GUID real da variável no documento quando existir, com fallback em `pluginData` do Figmify para variáveis cross-file).

---

### 5.2 Propriedades Nativas de Componente (`VARIANT`, `BOOLEAN`, `TEXT`, `INSTANCE_SWAP`)

#### Modelo de dados (`src-tauri/src/figma/parser.rs`, `src/types/index.ts`)
- `ComponentPropDef` (em `FigNode` de `COMPONENT_SET` e `SYMBOL` mestre):
  ```rust
  pub struct ComponentPropDef {
      pub id: String,
      pub name: String,
      /// "VARIANT" | "BOOLEAN" | "TEXT" | "INSTANCE_SWAP"
      pub prop_type: String,
      pub default_value: Value,
      #[serde(default)]
      pub preferred_values: Vec<String>, // componentKeys preferenciais (ex.: ícones)
  }
  ```
- Em camadas filhas de mestres (`FigNode`):
  - `component_prop_refs: HashMap<String, String>` (ex.: `"visible" -> prop_def_id`, `"characters" -> prop_def_id`, `"mainComponent" -> prop_def_id`).
- Em `InstanceRef`:
  - `component_prop_values: HashMap<String, Value>` (valores efetivos na instância para props `BOOLEAN`, `TEXT` e `INSTANCE_SWAP`).
- Em `ComponentSetInfo` (`editor/components.rs`):
  - Além de `properties: HashMap<String, Vec<String>>` (variantes), expor `prop_defs: Vec<ComponentPropDef>` para a UI do Inspetor e para o MCP `list_component_sets`.

#### Leitura Kiwi (`src-tauri/src/figma/parser.rs`)
- Ler `componentPropDefs` de `COMPONENT_SET` / `SYMBOL` (extraindo `id`, `name`, `type`, `initialValue` / `varValue` e `preferredValues`).
- Ler `componentPropRefs` de camadas filhas (mapeando `nodeField`: `VISIBLE` → `"visible"`, `TEXT_DATA` → `"characters"`, `OVERRIDDEN_SYMBOL_ID` → `"mainComponent"`).
- Ler `componentPropAssignments` em `INSTANCE`s e sincronizar com o estado real das camadas filhas (visibilidade, texto e `symbol_id` de sub-instâncias).
- Normalizar sufixos internos do Figma (`#12:3`) nos nomes de exibição preservando o `id` original para round-trip lossless.

#### Edição, Propagação e Round-Trip (`src-tauri/src/editor/components.rs`, `ops.rs`, `roundtrip/variants/mod.rs`)
- Novo `EditorOp::SetInstanceProperty { node_id: String, prop_name: String, value: Value }`:
  - **`BOOLEAN`:** atualiza `component_prop_values` e define `visible` nas camadas filhas que referenciam a prop; recalcula `taffy` (ex.: ocultar ícone esquerdo fecha o espaço automaticamente).
  - **`TEXT`:** atualiza `component_prop_values`, `overrides` e `text.characters` no nó `TEXT` referenciado.
  - **`INSTANCE_SWAP`:** recebe um `symbol_id` ou `component_key` (ex.: `shadcn:icon/plus`), localiza o `SYMBOL` alvo entre os documentos abertos e substitui a sub-instância referenciada preservando posição/tamanho (`16×16`) e a cor/token de stroke herdado do botão/alerta/input!
- `switch_instance_variant` preserva `component_prop_values` (booleanos, textos e ícones trocados) ao mudar `variant` ou `size`, reaplicando-os sobre a nova variante.
- `roundtrip/variants/mod.rs` grava `componentPropDefs` para todos os 4 tipos, preserva `componentPropRefs` nos mestres e grava as alterações de visibilidade/texto/sub-instância em `symbolOverrides` (seguindo a regra de override paths já consolidada).
- **Prioridade em IR, MCP e Code Connect (inalterada):** `valor fixo > override / componentPropValue > variante > valor padrão`. `CodeConnectEntry::resolve_props` consulta `component_prop_values` no mesmo nível de `overrides` (com `overrides` explícito vencendo em caso de conflito).

---

### 5.3 Biblioteca Nativa `ShadcnUI.ds.fig` e Perfil Embutido

#### Gerador offline (`src-tauri/src/figma/shadcn_kit/`) **(proposta de estrutura)**
Submódulo dedicado dividido por responsabilidade (`mod.rs`, `variables.rs`, `icons.rs`, `components.rs`, `templates.rs`):

1. **Página 1 — `Tokens & Styles`:**
   - Quadro visual documentando os 32 tokens semânticos organizados em pares superfície/foreground (*Base*, *Card & Popover*, *Primary & Secondary*, *Muted & Accent*, *Destructive*, *Borders & Focus*, *Charts*, *Sidebar*) e os 8 presets de estilo. Cada swatch tem seu fill vinculado à variável real para refletir trocas de tema ao vivo.

2. **Página 2 — `Icons (Lucide)`:**
   - **32 ícones Lucide vetoriais** como `SYMBOL`s 16×16 (`strokeWeight: 1.75`, `strokeCap: "ROUND"`, `strokeJoin: "ROUND"`, `vector_paths` abertos compatíveis com DOM/SVG, Skia e Figma Desktop):
     `plus`, `search`, `check`, `x`, `chevron-down`, `chevron-right`, `chevron-left`, `arrow-right`, `settings`, `user`, `mail`, `lock`, `bell`, `calendar`, `home`, `layout-dashboard`, `credit-card`, `trash-2`, `pencil`, `copy`, `download`, `upload`, `filter`, `sliders-horizontal`, `alert-circle`, `info`, `check-circle-2`, `sun`, `moon`, `more-horizontal`, `external-link`, `sparkles`.
   - `componentKey` canônico: `shadcn:icon/<slug>` (ex.: `shadcn:icon/plus`). Stroke vinculado a `color/foreground` (ou sobrescrito pelo contexto do componente pai, ex.: `color/primary-foreground` dentro de `Button variant=default`).

3. **Página 3 — `Components` (20 `COMPONENT_SET`s essenciais com Auto Layout e paridade 1:1 com React):**

   | Categoria | Componente | `componentKey` base | Variantes (`VARIANT`) | Props (`BOOLEAN` / `TEXT` / `INSTANCE_SWAP`) |
   | --- | --- | --- | --- | --- |
   | Ações | `Button` | `shadcn:button` | `variant` (`default`, `secondary`, `outline`, `ghost`, `destructive`, `link`), `size` (`sm`, `default`, `lg`, `icon`) | `label` (TEXT), `showLeftIcon` (BOOL), `leftIcon` (SWAP), `showRightIcon` (BOOL), `rightIcon` (SWAP), `disabled` (BOOL) |
   | Ações | `Badge` | `shadcn:badge` | `variant` (`default`, `secondary`, `destructive`, `outline`) | `label` (TEXT) |
   | Ações | `Avatar` | `shadcn:avatar` | `size` (`sm`, `default`, `lg`) | `fallback` (TEXT) |
   | Formulários | `Input` | `shadcn:input` | `state` (`default`, `focus`, `error`, `disabled`) | `placeholder` (TEXT), `showIcon` (BOOL), `icon` (SWAP) |
   | Formulários | `Textarea` | `shadcn:textarea` | `state` (`default`, `error`, `disabled`) | `placeholder` (TEXT) |
   | Formulários | `Label` | `shadcn:label` | `required` (`false`, `true`) | `text` (TEXT) |
   | Formulários | `Checkbox` | `shadcn:checkbox` | `checked` (`false`, `true`), `disabled` (`false`, `true`) | `label` (TEXT) |
   | Formulários | `Switch` | `shadcn:switch` | `checked` (`false`, `true`), `disabled` (`false`, `true`) | `label` (TEXT) |
   | Formulários | `Select` | `shadcn:select` | `state` (`default`, `disabled`) | `placeholder` (TEXT) |
   | Estrutura | `Card` | `shadcn:card` | `variant` (`default`, `metric`) | `title` (TEXT), `description` (TEXT), `value` (TEXT), `showFooter` (BOOL) |
   | Estrutura | `Tabs` | `shadcn:tabs` | `activeTab` (`first`, `second`) | `tab1` (TEXT), `tab2` (TEXT), `tab3` (TEXT) |
   | Estrutura | `Separator` | `shadcn:separator` | `orientation` (`horizontal`, `vertical`) | — |
   | Estrutura | `SidebarNavItem` | `shadcn:sidebar-nav-item` | `active` (`false`, `true`) | `label` (TEXT), `showIcon` (BOOL), `icon` (SWAP), `showBadge` (BOOL), `badge` (TEXT) |
   | Estrutura | `Table` | `shadcn:table` | `density` (`default`, `compact`) | `header1..3` (TEXT) |
   | Estrutura | `Skeleton` | `shadcn:skeleton` | `variant` (`line`, `card`, `avatar`) | — |
   | Feedback | `Alert` | `shadcn:alert` | `variant` (`default`, `destructive`) | `showIcon` (BOOL), `icon` (SWAP), `title` (TEXT), `description` (TEXT) |
   | Feedback | `Progress` | `shadcn:progress` | `value` (`25`, `50`, `75`, `100`) | — |
   | Feedback | `Dialog` | `shadcn:dialog` | `size` (`sm`, `default`, `lg`) | `title` (TEXT), `description` (TEXT), `confirmLabel` (TEXT), `cancelLabel` (TEXT) |
   | Feedback | `DropdownMenu` | `shadcn:dropdown-menu` | `variant` (`default`, `withIcons`) | `item1..3` (TEXT) |
   | Feedback | `Tooltip` | `shadcn:tooltip` | `side` (`top`, `bottom`) | `text` (TEXT) |

   *(Nota de paridade: para `Button` — 6 variantes × 4 tamanhos = 24 combinações — a geração em Rust cria o conjunto completo com Auto Layout e `height`/`padding`/`cornerRadius` vinculados à coleção `Style`.)*

4. **Coleções nativas de Variáveis no `ShadcnUI.ds.fig`:**
   - **Coleção `Theme` (`Light` | `Dark`):** os **32 tokens semânticos** idênticos a `SHADCN.defaults` em `src-tauri/src/workspace/web_app/scheme.rs` (fonte única de verdade compartilhada entre `scheme.rs` e `shadcn_kit/variables.rs` para eliminar qualquer divergência entre Canvas e app gerado!).
   - **Coleção `Style` (`Vega` | `Nova` | `Maia` | `Lyra` | `Mira` | `Luma` | `Sera` | `Rhea`):** variáveis `FLOAT` e `STRING` controlando o sistema geométrico/tipográfico:
     - `radius/control` (`--radius`), `radius/card`, `radius/badge`
     - `spacing/control-x`, `spacing/control-y`, `spacing/card`, `spacing/gap`
     - `size/control-sm`, `size/control-md`, `size/control-lg`
     - `font/sans` (`"Inter"` na maioria; `"JetBrains Mono"` em `Lyra`)
     - Valores-base **(proposta)**:
       - `Vega`: radius 8px, card 12px, control 36px, pad-card 24px, gap 12px (`Inter`)
       - `Nova`: radius 8px, card 10px, control 32px, pad-card 16px, gap 8px (`Inter`)
       - `Maia`: radius 14px, card 20px, control 40px, pad-card 28px, gap 16px (`Inter`)
       - `Lyra`: radius 0px, card 0px, control 34px, pad-card 20px, gap 10px (`JetBrains Mono`)
       - `Mira`: radius 6px, card 8px, control 28px, pad-card 14px, gap 6px (`Inter`)
       - `Luma`: radius 12px, card 18px, control 38px, pad-card 24px, gap 14px (`Inter`)
       - `Sera`: radius 6px, card 10px, control 36px, pad-card 22px, gap 12px (`Inter`)
       - `Rhea`: radius 10px, card 14px, control 36px, pad-card 24px, gap 12px (`Inter`)

#### Paridade obrigatória com o app gerado (`templates/web/stacks/shadcn/`)
- Para honrar o invariante *"Todo import do catálogo e do Code Connect de um perfil incluído precisa existir no app"*:
  - Os 20 componentes do perfil embutido `shadcn-ui` (`alert`, `avatar`, `badge`, `button`, `card`, `checkbox`, `dialog`, `dropdown-menu`, `input`, `label`, `progress`, `select`, `separator`, `sidebar` exportando `Sidebar` e `SidebarNavItem`, `skeleton`, `switch`, `table`, `tabs`, `textarea`, `tooltip`) existirão como arquivos `.tsx` reais em `src-tauri/templates/web/stacks/shadcn/src/components/ui/`.
  - **Código 100% idiomático ao shadcn/ui oficial (decisão aprovada):** os 20 `.tsx` mantêm classes Tailwind padrão do shadcn/ui (sem injetar variáveis CSS customizadas de altura/padding/gap nos `.tsx`), garantindo compatibilidade limpa com `shadcn add`. A troca entre os 8 estilos (`Vega`..`Rhea`) atualiza raio, densidade, alturas e fonte (`JetBrains Mono` no `Lyra`) ao vivo no **Canvas**, sincroniza cores + `--radius` em `theme.css` e `"style": "radix-<estilo>"` em `components.json` (formato composto da CLI v4 reconhecido por `registry.rs`), e informa o estilo ativo ao agente de **Code** via MCP ao implementar.
  - **APIs compostas idiomáticas (proposta):** os componentes compostos (`dialog`, `tabs`, `select`, `table`, `dropdown-menu`, `tooltip`, `sidebar`) exportam suas subpeças canônicas do shadcn mapeadas via `slots` no Code Connect (como já ocorre em `alert.tsx`), com exports raiz montando limpo sob `web_app/tests.rs::catalog_check`; `card.tsx` mantém retrocompatibilidade com suas props opcionais `label`/`value` além de `CardHeader`/`CardTitle`/`CardDescription`/`CardContent`/`CardFooter`.
  - **(proposta)** Todos os primitivos interativos usam o pacote unificado `radix-ui@1.9.1` já pinado em `templates/web/stacks/shadcn/package.json` (preservando o script `"shadcn": "npx --yes shadcn@4.24.1"` adicionado em `b0e2946`) e ícones internos simples em SVG compatíveis com Lucide — **sem adicionar novas dependências npm nem exigir regeneração multiplataforma de `package-lock.json`**. `components.json` do template já traz `"iconLibrary": "lucide"` (preservando compatibilidade com `npm run shadcn -- add @shadcn/login-01 --dry-run --yes` em `scripts/test-web-app.mjs`) e `preset_shadcn_ui()` mantém `agent_toolkit: None`.
  - Em `workspace/project.rs`: criar projeto com `profileId == "shadcn-ui"` inicia em modo **Dark** por padrão (preservando os testes existentes de perfis embutidos, alternável para Light em 1 clique no Canvas) e grava `Telas.fig` + `Biblioteca.ds.fig` (`ShadcnUI.ds.fig`) automaticamente em `blank` e `template` (no modo `figma`, o usuário pode optar por anexar ou adicionar a biblioteca depois). Os templates `Login`, `Painel` e `Checkout` para `shadcn-ui` são compostos com instâncias reais da `Biblioteca.ds.fig` e tokens semânticos (`color/background`, `color/card`, `color/border`, `color/foreground`, `color/muted-foreground`).
  - Também oferecer ação **"Adicionar biblioteca shadcn (.ds.fig)"** na aba **Assets** quando o perfil ativo é `shadcn-ui` e o projeto ainda não possui biblioteca aberta.

---

### 5.4 Temas Dinâmicos (`tweakcn` + `shadcn/ui Create`)

Novo módulo `src-tauri/src/design_systems/shadcn_theme.rs`:

1. **Importação de CSS `tweakcn` / shadcn:**
   - Parser estruturado que lê apenas declarações `--nome: valor;` dentro de blocos `:root`, `.dark` e `@theme inline` (rejeitando regras CSS arbitrárias, `@import`, `url()`, seletores maliciosos ou payloads acima de 256 KiB).
   - Aceita cores em **OKLCH, HSL, RGB e HEX** reaproveitando e promovendo `src-tauri/src/workspace/web_app/color.rs` para um helper compartilhado de cor (com conversão precisa OKLCH/HSL → sRGB `#RRGGBB` / `RgbaColor` para o Canvas/Figma, preservando valores CSS válidos para `theme.css`).
   - Aceita dimensões `--radius` em `rem` ou `px` (convertendo `1rem = 16px` para as variáveis `FLOAT` do Figma).
   - Retorna uma prévia validada contendo: tokens Light/Dark reconhecidos, alertas de contraste WCAG (usando as mesmas regras de `scheme.rs`) e quaisquer tokens desconhecidos ignorados.

2. **Presets do `shadcn/ui Create`:**
   - Aceita configuração estruturada:
     - `style`: `vega` | `nova` | `maia` | `lyra` | `mira` | `luma` | `sera` | `rhea`
     - `baseColor`: `zinc` | `neutral` | `slate` | `stone` | `gray`
     - `accentTheme`: `default` | `blue` | `emerald` | `violet` | `rose` | `orange` | `amber` | `green` | `red` | `yellow`
     - `radius`: `0` | `0.3rem` | `0.5rem` | `0.625rem` | `0.75rem` | `1rem` (com `Lyra` travando `0` por padrão, conforme a spec oficial, com aviso claro na UI)
     - `iconLibrary`: `lucide` | `tabler` | `hugeicons` | `phosphor` | `remixicon`
     - `base`: `radix` | `base` (sincronizado com `primitives` do perfil: `radix-ui` vs `base-ui`)
   - Também aceita colar a URL/query ou flags de preset do `shadcn/ui Create` (extraindo apenas os parâmetros conhecidos da lista acima, nunca executando comandos nem acessando rede).

3. **Aplicação no Canvas e Sincronização com o Código:**
   - Comando Tauri `preview_shadcn_theme` (somente leitura: valida entrada e devolve diff de tokens + alertas de contraste WCAG).
   - Comando Tauri `apply_shadcn_theme` (escrita controlada):
     - Atualiza as variáveis da coleção `Theme` (modos `Light` e `Dark`) e aplica o modo correspondente na coleção `Style` no `.ds.fig` (propagando para os frames abertos via `library.rs` em transação undoable).
     - Atualiza `reference_tokens` do perfil ativo e persiste `.figmify/design-systems.json` atomicamente quando houver repositório aberto.
     - **Guarda de `base` (`radix` vs. `base-ui`) (proposta):** se o repositório já possuir componentes locais em `radix-ui` (`asChild`) e o preset indicar `base: "base"`, o diálogo exibe aviso explícito de que o código local não será convertido nem terá pacotes instalados, mantendo `components.json` e `profile.primitives` coerentes com o código local salvo confirmação consciente para projetos novos/customizados.
     - **Sincronização 1:1 com o código do projeto (decisão aprovada — apenas mediante marcação explícita do usuário, nunca a partir de `Mode::Design`):**
       - Grava em `src/styles/theme.css` (via `write_scoped_file`) os valores **exatos** do tema escolhido em blocos `:root { ... }` e `.dark { ... }` (junto com `--brand` e `--brand-foreground`), **sem reescrever silenciosamente cores por `complete_export`** — divergências de contraste WCAG são mostradas como alertas revisáveis na prévia antes de aplicar, garantindo paridade visual 1:1 entre Canvas e app. Exportações genéricas de Tokens continuam usando `complete_export`.
       - Deixa o bloco `@theme inline` em `src/styles/index.css` (sem duplicar em `theme.css`) **(proposta)**.
       - Alinha a classe `dark` na tag `<html>` de `index.html` ao modo Light/Dark ativo no Canvas (apenas adicionando/removendo `dark` no atributo `class` de `<html>` em apps criados pelo Figmify, sem sobrescrever outros atributos ou conteúdo).
       - Atualiza `"style": "<base>-<estilo>"` (ex.: `"radix-nova"`) e `"iconLibrary"` em `components.json` preservando `registries` e campos avançados (respeitando `reserve_turn()`).
   - **Exportação standalone `tweakcn` / Tailwind v4 (`src-tauri/src/figma/tokens.rs`):**
     - Adicionar saída dedicada `shadcn_css` (para cópia/exportação fora de `theme.css`) com `:root { ... }`, `.dark { ... }` e `@theme inline { --color-background: var(--background); ... --radius-sm: calc(var(--radius) - 4px); ... }`, pronta para colar no `globals.css` de outros projetos ou reimportar no `tweakcn`.

---

### 5.5 Experiência de Prototipagem no Canvas (UI)

1. **Aba `Assets` (`src/editor/LayerTree.tsx` + `CanvasViewport.tsx`):**
   - Passa a priorizar os `ComponentSet`s e `SYMBOL`s reais das bibliotecas abertas (`.ds.fig` e mestres locais), organizados por categoria (*Ações*, *Formulários*, *Estrutura*, *Feedback*, *Ícones*) com filtro por nome/categoria e badge de quantidade de variantes.
   - Arrastar ou clicar `+` dispara instanciação real (`instantiate_component` com suporte a coordenadas `(x, y)` e container alvo sob o cursor no drop!), criando `INSTANCE` com `resolution: "cross_file_ds"` ou `"local"` e propagação live.
   - Itens presentes apenas no catálogo de código/perfil (sem mestre no `.fig`) continuam listados em seção separada *Sugestões do perfil* com fallback `insert_ds_component`.
   - Quando o perfil ativo for `shadcn-ui` e não houver biblioteca shadcn aberta, exibe um cartão discreto **"Adicionar biblioteca shadcn/ui"** que cria/anexa `Biblioteca.ds.fig` ao workspace.

2. **Barra de Modos Multi-Coleção (`CanvasViewport.tsx` e `DesignEditorPanel.tsx`):**
   - Na barra flutuante do frame no Canvas e na seção *Componentes, Variantes & Modes* do Inspetor, exibir um seletor por `VariableCollection` ativa (ex.: `Theme: Dark ▾` · `Style: Vega ▾`) + botão compacto **Tema shadcn** (quando o perfil ativo tem `spec === "shadcn-registry"`).
   - O diálogo/popover **Tema shadcn** (acessível também na aba **Tokens**) oferece duas abas limpas:
     - **Presets (`shadcn/ui Create`):** seletores de Estilo (8 opções), Cor base, Acento, Raio, Biblioteca de ícones e Base (`Radix UI` / `Base UI`) com prévia imediata de swatches Light/Dark e status de contraste.
     - **Importar `tweakcn` CSS:** campo para colar o CSS do `tweakcn`, prévia dos tokens extraídos + botão **Copiar CSS (`tweakcn` / Tailwind v4)**.
     - Rodapé com opção desmarcada por padrão em repositórios externos (e marcada com aviso claro em projetos criados pelo Figmify) para sincronizar `src/styles/theme.css` e `components.json`.

3. **Inspetor de Propriedades de Componente (`DesignEditorPanel.tsx`):**
   - Ao selecionar uma `INSTANCE` vinculada a um `ComponentSet` ou `SYMBOL` com `prop_defs`:
     - `VARIANT`: selects existentes por propriedade.
     - `BOOLEAN`: switches/checkboxes limpos (ex.: `showLeftIcon`, `disabled`, `showFooter`).
     - `TEXT`: inputs inline ligados diretamente à camada de texto da instância.
     - `INSTANCE_SWAP`: botão seletor com popover de busca pelos ícones/componentes elegíveis (filtrando por `preferredValues` ou pela página `Icons`), mostrando o SVG vetorial de cada ícone e trocando em um clique via `EditorOp::SetInstanceProperty`.

---

### 5.6 Compatibilidade com Kits `.fig` da Comunidade

Quando o usuário importa um `.fig` baixado de **Obra shadcn/ui**, **shadcncraft**, **Pietro Schirano** ou **Sitsiilia Bergmann**:

1. **Leitura fiel do arquivo:**
   - Múltiplas coleções de variáveis (ex.: Primitivos Tailwind → Semânticos Light/Dark → Modos de Estilo/Raio do shadcncraft) são resolvidas com `VARIABLE_ALIAS` encadeados e expostas individualmente nos seletores de modo do Canvas.
   - Propriedades `VARIANT`, `BOOLEAN`, `TEXT` e `INSTANCE_SWAP` são decodificadas de `componentPropDefs`/`componentPropRefs`/`componentPropAssignments`, permitindo alternar estados e ícones Lucide diretamente no Inspetor sem desvincular a instância.
   - Campos Kiwi não modelados permanecem preservados no `RawFigArchive` para round-trip lossless.

2. **Auto-pareamento inteligente de Code Connect (`src-tauri/src/code_connect/shadcn_match.rs`) (proposta):**
   - `CodeConnectRegistry::find_match` permanece **puro sobre os vínculos salvos em `entries`** (preservando `code_connect/styles.rs`, a cobertura fiel e o contrato de `docs/product-decisions.md` de só alterar o registro a pedido do usuário).
   - `shadcn_match.rs` atua em dois pontos claros:
     1. **`auto_discover_code_connect` (ação explícita do usuário / assistente ao importar `.fig` comunitário):** normaliza caminhos e prefixos comuns dos 4 kits (`Primitives/`, `UI/`, `Components/`, `Forms/`, `Inputs/`, `Navigation/`, `Feedback/`, `Overlays/`, `Data Display/`, `shadcn/`, `Base/`), mapeia sinônimos comuns de props (`Variant`/`Type`/`Style` → `variant`, `Size` → `size`, `Disabled` → `disabled`, `Checked`/`Selected` → `checked`, `Label`/`Title`/`Text` → `children`, `Placeholder` → `placeholder`) e cria vínculos (`source: "auto_discovered"`) **apenas para componentes confirmados no repositório ou nos 20 componentes embutidos do perfil ativo**, sem nunca sobrescrever vínculos manuais nem inventar props inexistentes.
     2. **Diagnóstico enriquecido de não mapeados (somente leitura em `audit_ds_coverage`, `get_implementation_context` e `CodeConnectView`):** sem inflar artificialmente `coverage_percent`, classifica instâncias não mapeadas de kits comunitários com `suggestedKind`:
        - Camada **`OC / ...`** do Obra (ex.: `OC / Dropzone`, `OC / Timeline`, `OC / Star Rating`) → `obra_custom` (componente customizado local, nunca confundido com `@shadcn`).
        - Componentes oficiais do ecossistema shadcn ainda ausentes no projeto (ex.: `Accordion`, `Sheet`, `Popover`, `RadioGroup`, `Slider`, `Command`, `Breadcrumb`, `Pagination`) → `shadcn_registry_item` com dica do item `@shadcn/<slug>` para o usuário/agente revisar e instalar em **Code**.

---

### 5.7 Evolução do Agente de Código no Modo Figma (`Mode::Design`) e Handoff para `Mode::Code`

#### Novas ferramentas MCP (`src-tauri/src/mcp_server/`)

Todas as ferramentas obedecem às regras de `mcp_server/AGENTS.md` (schemas sem `oneOf`, `additionalProperties` explícito em mapas dinâmicos, leitura disponível em Design e Code, escrita estritamente restrita a `Access::Canvas` durante turno ativo de Design, rótulos `"Agente: ..."` no histórico):

| Ferramenta | Escopo | Finalidade |
| --- | --- | --- |
| `list_component_sets` | Leitura (Design + Code) | Lista `ComponentSet`s, `SYMBOL`s e ícones disponíveis nas bibliotecas abertas (com `docId`, `setId`, `componentKey`, categorias, opções de `VARIANT` e `propDefs` de `BOOLEAN`/`TEXT`/`INSTANCE_SWAP`), com filtro opcional por `query` e paginação. |
| `list_variable_collections` | Leitura (Design + Code) | Lista todas as `VariableCollection`s abertas, seus modos (`Light`/`Dark`, `Vega`..`Rhea`, ou coleções importadas) e resumo das variáveis semânticas por coleção. |
| `instantiate_component` | Escrita (Design) | Instancia um componente real da biblioteca (`docId`, `parentId`, `componentSetId` ou `componentName`/`componentKey`, `x`, `y`, `width`, `height`, `variantProps`, `componentProps`, `labelText`) em uma transação undoable. |
| `set_instance_properties` | Escrita (Design) | Atualiza propriedades `BOOLEAN`, `TEXT` e `INSTANCE_SWAP` de uma `INSTANCE` existente (`docId`, `nodeId`, `properties`). |
| `set_collection_mode` | Escrita (Design) | Aplica o modo de uma coleção específica (`docId`, `nodeId`, `collection`, `mode`) — permitindo combinar `Theme: Light` + `Style: Nova` independentemente. |
| `apply_shadcn_theme` | Escrita (Design — **somente Canvas**) | Aplica um preset `shadcn/ui Create` ou CSS `tweakcn` nas variáveis da biblioteca no Canvas e atualiza os frames abertos (sem nunca tocar arquivos do repositório). |

#### Evolução do `compose_frame` (`src-tauri/src/editor/compose.rs` + `mcp_server/compose.rs`)
- **Hierarquia aninhada com Auto Layout:** cada item em `elements` pode ser:
  - um `FRAME` filho com `autoLayout` (`direction`, `spacing`, `padding`, `paddingX`, `paddingY`, `primaryAlign`, `counterAlign`, `primarySizing`, `counterSizing`, `wrap`) e seus próprios `elements` filhos (até profundidade máxima 6);
  - uma forma/texto (`RECTANGLE`, `ELLIPSE`, `LINE`, `TEXT`);
  - uma instância de componente (`componentName` ou `componentKey`) com `variantProps` e `componentProps` opcionais.
- **Teto preservado:** a soma recursiva de todas as camadas criadas em uma chamada continua limitada a **128 camadas** por transação (`MAX_ELEMENTS`).
- **Tokens semânticos em `compose_frame`:** aceita `fillToken`, `strokeToken`, `radiusToken` (além de `fillHex`/`strokeHex`/`strokeWeight`/`cornerRadius`) e `modes` opcionais no frame raiz (ex.: `{"Theme": "Dark", "Style": "Vega"}`). Quando um token é informado, o valor inicial é resolvido da coleção no modo ativo e vinculado em `bound_variables` — eliminando drift de cor/raio já na criação pelo agente!
- **Instanciação real automática:** quando `componentName` ou `componentKey` corresponde a um `ComponentSet` ou `SYMBOL` em qualquer documento/biblioteca aberta, `compose_frame` (e `insert_ds_component`) cria uma **`INSTANCE` real** vinculada ao mestre e já aplica `variantProps`/`componentProps`/`labelText`, recorrendo à forma sintética apenas se não houver mestre na biblioteca.
- **Compatibilidade de schema:** os itens recursivos continuam declarados como objeto plano sem `oneOf` (compatível com Codex/OpenAI, Claude Code e Devin CLI).

#### Evolução de prompts e contexto ACP (`src-tauri/src/acp/turn.rs`, `mcp_server/context.rs`, `figma/ir.rs`)
- **Em `Mode::Design`:** quando `uses_registry(ws)` ou o perfil ativo for `shadcn-ui`, acrescentar instruções concisas orientando o agente a:
  1. Consultar `list_component_sets`, `list_variable_collections` e `get_shadcn_context` antes de compor telas;
  2. Preferir instâncias reais da biblioteca (`compose_frame` com `componentName` + `variantProps`/`componentProps` ou `instantiate_component`) e contêineres com Auto Layout + tokens semânticos (`color/background`, `color/card`, `color/border`, `color/foreground`, `color/muted-foreground`) em vez de retângulos e cores hardcoded;
  3. Usar `set_collection_mode`, `switch_instance_variant` e `set_instance_properties` para iterar variações e temas pedidos pelo usuário.
- **Em `Mode::Code`:**
  - `get_implementation_context` inclui `activeModes` (por coleção), `componentProps` resolvidos (incluindo o nome do ícone Lucide em `INSTANCE_SWAP` e flags `BOOLEAN`) e origem do pareamento Code Connect.
  - `build_design_ir` reflete `activeModes` no cabeçalho (ex.: `Theme=Dark, Style=Nova`) e usa `component_prop_values` ao gerar os snippets de uso React.
  - Assim, ao clicar em **Implementar**, o agente de Code recebe exatamente quais componentes shadcn, variantes, props booleanas, ícones, estilo (`Vega`..`Rhea`) e tokens semânticos foram usados no protótipo do Canvas, podendo instalar componentes extras via MCP/CLI do shadcn quando necessário.

---

## 6. Decisões Deixadas ao Planejador / Implementador

- Divisão exata das tarefas do plano de implementação em fatias verticais testáveis (ex.: 1. Motor de variáveis multi-coleção + `componentPropDefs`; 2. Gerador `ShadcnUI.ds.fig` + 20 componentes no template web + perfil `shadcn-ui`; 3. Temas `tweakcn`/`shadcn Create` + exportação `@theme inline`; 4. UI de Assets/Inspetor/Tema; 5. Auto-matcher comunitário + novas ferramentas MCP + `compose_frame` aninhado + prompts ACP).
- Coordenadas internas, espaçamentos exatos dos swatches na página `Tokens & Styles` e caminhos SVG exatos dos 32 ícones Lucide no gerador Rust (desde que sigam stroke 1.75–2px, grid 24×24 escalado para 16×16 e renderizem limpos no DOM/SVG, Skia e Figma Desktop).
- Estrutura interna de componentes React auxiliares para o diálogo **Tema shadcn** e o popover de troca de ícone `INSTANCE_SWAP` no Inspetor.
- Atualização dos documentos de usuário e agentes impactados (`docs/guia-de-uso.md`, `docs/code-e-agente.md`, `docs/product-decisions.md` se algum contrato ampliar, `AGENTS.md` locais) e dos mocks IPC em `tests/studio/tauri.mjs` na mesma entrega.

---

## 7. Estratégia de Verificação

Antes de considerar o projeto concluído, validar todas as camadas afetadas:
- `pnpm check:harness` (paridade IPC, permissões Tauri e `AGENTS.md`).
- `pnpm test:figma` (round-trip lossless com variáveis multi-coleção, `componentPropDefs` dos 4 tipos, `ShadcnUI.ds.fig` reaberto e validado no parser e no normalizador Kiwi v101).
- `pnpm test:rust` e `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored` (motor de modos multi-coleção, parser `tweakcn`/`shadcn Create`, auto-matcher dos 4 kits comunitários, novas ferramentas MCP em ponte loopback autenticada e separação rígida Canvas vs. Code).
- `pnpm test:template` (criação de projeto `shadcn-ui` com os 20 componentes `.tsx`, `npm install`, `tsc`, build Vite e prévia de componentes sem erros).
- `pnpm test`, `pnpm build` e `pnpm test:studio` (Assets com instanciação real, Inspetor com `VARIANT`/`BOOLEAN`/`TEXT`/`INSTANCE_SWAP`, seletores multi-coleção e fluxo de Tema shadcn).
