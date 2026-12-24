# src-tauri/src/storybook — Storybook Híbrido e Component Workbench

Conecta em servidores/builds estáticos do Storybook (`index.json` / `stories.json`) e escaneia componentes React/TypeScript do repositório via `tree-sitter` quando não há Storybook configurado.

## Mapa do módulo

- [mod.rs](mod.rs) — `StorybookCatalog`, `ScannedComponent`, cliente HTTP para `index.json`/`stories.json`, scanner TSX, reconhecimento de entradas públicas de `package.json` e associação de stories (`match_story`).
- [preview.rs](preview.rs) e [workbench_runner.mjs](workbench_runner.mjs) — `WorkbenchPreviewManager`, detecção estática de projetos React + Vite com `index.html`, aprovação persistida por hash SHA-256 (`dev.figmify.app/workbench-preview-trust-v1.json`) e servidor Vite temporário em `127.0.0.1` que executa o app real com inspetor visual da árvore React em Shadow DOM sem alterar arquivos do repositório.

## Invariantes críticos

- **Análise estática segura:** o scanner de componentes e a detecção de prévia real (`preview.rs`) leem apenas arquivos via `scoped_entry`; nunca execute código ou scripts do repositório alvo sem aprovação explícita da pessoa.
- **Prévia real isolada e sem sujeira (`preview.rs`):** o runner Node/Vite e o manifesto de componentes ficam em diretório temporário fora do repositório, nunca alteram o projeto alvo, escutam apenas em `127.0.0.1` com token de sessão, executam `node` diretamente sem shell em grupo de processos próprio e encerram ao trocar de projeto/repositório ou sair do app.
- **Compatibilidade com Storybook v7+ e v6:** suporte tanto `index.json` quanto fallback `stories.json`, preservando normalização de URL e matching determinístico de story IDs usados pelo Code Connect.
- **Snapshots de referência protegidos:** os testes integrados em `src-tauri/tests/storybook.rs` e `tests/storybook/` comparam o catálogo e a renderização visual com snapshots aprovados em `tests/storybook/snapshots/`. Nunca atualize snapshots para mascarar regressões.

## Validação

```bash
pnpm test:rust
pnpm test:storybook
```
