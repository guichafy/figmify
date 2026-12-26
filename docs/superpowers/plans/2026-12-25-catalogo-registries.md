# Catálogo de registries Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Escolher registries do shadcn, navegar pelos itens antes de instalar e criar projetos em Radix ou Base UI.

**Architecture:** `shadcn_cli.rs` continua sendo o único lugar que executa a CLI e ganha `view` e busca paginada. `shadcn.rs` escolhe e remove origens em `components.json`. A tela se divide em catálogo, diretório e projeto. O app ganha uma terceira stack que compartilha quase tudo com a atual.

**Tech Stack:** Rust, Tauri v2, React 19, Tailwind v4, `shadcn@4.24.1`, `@base-ui/react@1.10.0`.

**Spec:** [2026-12-25-catalogo-registries-design.md](../specs/2026-12-25-catalogo-registries-design.md)

## Global Constraints

- Nada consulta a rede ao abrir a tela; navegar nunca grava no projeto nem executa código do item.
- Endereços de origens configuradas não chegam à interface.
- Textos em pt-BR; identificadores, comentários e testes em inglês. Sem commit, porque não foi pedido.

## Review Focus

- Uma origem fora do ar em **Todos**: as outras aparecem, e a tela diz qual falhou.
- Trocar de item ou origem antes da resposta: a resposta antiga é descartada.
- Remover origem com autenticação: recusa, sem mudar o arquivo.
- Item sem código ou cuja simulação falha: o detalhe abre com o que existe.
- Repositório com perfis antigos: recebe o perfil Base UI sem mudar o perfil ativo.

### Task 1: Origens em `components.json`

**Files:** `src-tauri/src/design_systems/shadcn.rs`, `src-tauri/src/lib.rs`

- Produces: `RegistryListing { name, description, homepage: Option<String>, items: Option<u64>, unavailable: bool }`; comandos `use_shadcn_registry(name) -> DetectedShadcnConfig` e `remove_shadcn_registry(name) -> DetectedShadcnConfig`.

- [x] Testes: `the_directory_puts_the_best_ranked_first`, `a_listed_registry_is_saved_with_the_address_of_the_directory`, `only_plain_origins_are_removed`
- [x] Implementar e passar

### Task 2: Busca paginada e detalhe

**Files:** `src-tauri/src/design_systems/shadcn_cli.rs`, `shadcn_cli/tests.rs`, `src-tauri/src/lib.rs`

- Produces: `search_shadcn_items(source: Option<String>, query, kind: Option<String>, offset: u32) -> SearchPage { items, total, next: Option<u32>, failed: Vec<String> }` (`source: None` é **Todos**); `view_shadcn_item(id) -> ItemDetail { id, title, description, files: [{path, content}], dependencies, registryDependencies, bases }`.

- [x] Testes: `every_registry_is_searched_and_a_broken_one_is_only_named`, `a_page_tells_where_the_next_one_starts`, `the_detail_reads_the_base_from_packages_and_imports`, `a_detail_never_changes_the_project`
- [x] Implementar e passar

### Task 3: Tela

**Files:** criar `RegistryCatalog.tsx`, `RegistryDirectory.tsx`, `RegistryProject.tsx` em `src/design-system/`; alterar `ShadcnRegistries.tsx`, `src/lib/tauri.ts`, `src/types/index.ts`, `tests/studio/tauri.mjs`, `tests/studio/component-catalog.spec.mjs`

- [x] Atualizar o mock e os testes, incluindo os itens de Review Focus
- [x] Implementar; `pnpm build` e os testes `shadcn` passam

### Task 4: App em Base UI

**Files:** `src-tauri/templates/web/{shared/shadcn,stacks/shadcn,stacks/shadcn-base}`, `web_app/{mod,scheme,export,tests}.rs`, `design_systems/mod.rs`, `src/lib/projects.ts`, `tests/projects.test.mjs`

- Produces: `Stack::ShadcnBase`; perfil incluído `shadcn-base-ui`.

- [x] Testes: `profiles_choose_their_stack`, os de paridade para os dois perfis incluídos e `appDetails`
- [x] Mover o que é comum para `shared/shadcn`, criar o modelo e gerar o `package-lock.json`
- [x] Em um app gerado, instalar `@shadcn/dialog` e `@cupertinoui/dialog` e conferir `npm run build`

### Task 5: Documentação e validação

- [x] Atualizar `docs/guia-de-uso.md`, `README.md`, `docs/product-decisions.md` e os `AGENTS.md` afetados
- [x] `pnpm check:harness`, `pnpm build`, `pnpm test`, `pnpm test:studio`, `pnpm test:rust`, `pnpm test:template`
