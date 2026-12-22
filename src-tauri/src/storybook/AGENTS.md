# src-tauri/src/storybook — Storybook Híbrido e Component Workbench

Conecta em servidores/builds estáticos do Storybook (`index.json` / `stories.json`) e escaneia componentes React/TypeScript do repositório via `tree-sitter` quando não há Storybook configurado.

## Mapa do módulo

- [mod.rs](mod.rs) — `StorybookCatalog`, `ScannedComponent`, cliente HTTP para `index.json`/`stories.json`, scanner TSX (`tree-sitter-typescript`), reconhecimento de entradas públicas de `package.json` e associação de stories (`match_story`).

## Invariantes críticos

- **Análise estática segura:** o scanner de componentes lê apenas texto/AST de `.tsx`, `.stories.tsx` e `package.json`; nunca execute código ou scripts do repositório alvo.
- **Compatibilidade com Storybook v7+ e v6:** suporte tanto `index.json` quanto fallback `stories.json`, preservando normalização de URL e matching determinístico de story IDs usados pelo Code Connect.
- **Snapshots de referência protegidos:** os testes integrados em `src-tauri/tests/storybook.rs` e `tests/storybook/` comparam o catálogo e a renderização visual com snapshots aprovados em `tests/storybook/snapshots/`. Nunca atualize snapshots para mascarar regressões.

## Validação

```bash
pnpm test:rust
pnpm test:storybook
```
