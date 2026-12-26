---
name: design-system-and-shadcn-toolkit
description: >-
  Protocolo para alterar perfis multi-Design System em 3 camadas, foco
  shadcn/ui (Radix e Base UI), biblioteca nativa Biblioteca.ds.fig, CLI do
  shadcn, catálogo de registries, Code Connect ou skills/MCPs em
  src-tauri/src/design_systems/, src-tauri/src/figma/shadcn_kit/,
  src-tauri/src/code_connect/ e src/design-system/.
---

# Alterar Design Systems, Registries shadcn e Toolkit

Garante integridade de segurança, isolamento de rede e paridade entre Radix UI e Base UI no ecossistema shadcn/ui do Figmify.

## Antes de editar

Leia [src-tauri/src/design_systems/AGENTS.md](../../../src-tauri/src/design_systems/AGENTS.md), [src-tauri/src/code_connect/AGENTS.md](../../../src-tauri/src/code_connect/AGENTS.md) e [src/design-system/AGENTS.md](../../../src/design-system/AGENTS.md).

## Checklist de invariantes

1. **Modelo em 3 camadas e perfis aposentados (`design_systems/mod.rs`):**
   - Preserve a separação: **Marca/Visual** vs **Arquitetura/Spec** (`proprietary-ds`, `shadcn-registry`, `npm-package`, `local-custom`) vs **Primitivos** (`proprietary`, `radix-ui`, `base-ui`, `react-aria`, `native`), sempre ortogonal aos Variable Modes (`editor/modes.rs`).
   - Os perfis incluídos são apenas `shadcn-ui` (Radix) e `shadcn-base-ui` (Base UI). Nunca reintroduza `Banco Laranja`, `Acme`, `Material Design 3` ou `Cupertino UI` como presets (`is_retired_preset`); Cupertino é o registry `@cupertinoui`.

2. **CLI do shadcn e catálogo de registries (`shadcn.rs`, `shadcn_cli.rs`, `npx.rs`):**
   - Toda execução da CLI vive em `shadcn_cli.rs` via `npx.rs` (pasta neutra, `PATH` sem pastas do repositório, timeout e resposta `"n"` contínua — lembre que `shadcn add --yes` retorna código 0 mesmo abortando sem resposta).
   - Ao alterar `shadcn_cli::PACKAGE`, atualize também [templates/web/stacks/shadcn/package.json](../../../src-tauri/templates/web/stacks/shadcn/package.json) **e** [templates/web/stacks/shadcn-base/package.json](../../../src-tauri/templates/web/stacks/shadcn-base/package.json), conferindo o formato de `--dry-run`.
   - `add` com pacotes e `init` exigem `InstallStore::allow` (consentimento por ação, não persistido) + `reserve_turn` + trava `node_modules`.
   - **Endereços ficam no backend:** a UI envia/recebe só nomes de registries. Sanitize mensagens de erro da CLI que trazem a URL da origem antes de retornar à interface.
   - **Código de registry é texto:** no frontend ([RegistryCatalog.tsx](../../../src/design-system/RegistryCatalog.tsx), [ShadcnRegistries.tsx](../../../src/design-system/ShadcnRegistries.tsx)), exiba código e `docs` como texto puro (sem `dangerouslySetInnerHTML` nem execução) e só consulte a rede mediante clique explícito.

3. **Skills e MCPs por Design System (`toolkit.rs`):**
   - `.figmify/design-systems.json` guarda apenas nomes de skills/MCPs; versões, commits e hashes ficam exclusivamente em `toolkit.rs`.
   - Ao atualizar um commit de skill em `toolkit.rs`, releia todos os arquivos baixados e atualize `hash` com `digest()` real (nunca confie no hash declarado pelo instalador). A cópia para `.agents/skills` e `.claude/skills` nunca substitui pasta existente nem segue symlinks externos.

4. **Temas shadcn e Code Connect (`shadcn_theme.rs`, `code_connect/`):**
   - Sincronização em disco (`allow_disk_sync = true`) só ocorre via ação explícita na UI, nunca pelo MCP de Design (`allow_disk_sync = false`).
   - Mantenha a prioridade idêntica na IR, MCP e [componentSnippet.ts](../../../src/lib/componentSnippet.ts): **valor fixo > override > variante > valor padrão**.

## Validação obrigatória

```bash
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib design_systems
pnpm test:rust
pnpm test
pnpm build
pnpm test:studio
pnpm check:harness
```

Se alterar os pacotes ou os componentes de template em `templates/web/`, valide também `pnpm test:template`.
