# src-tauri/src/fast_refresh — Detecção e Configuração de Fast Refresh (Vite)

Analisa repositórios React + Vite localmente e configura `@vitejs/plugin-react` com aprovação explícita da pessoa.

## Mapa do módulo

- [mod.rs](mod.rs) — plano read-only (`inspect_fast_refresh`), revisão e aplicação (`configure_fast_refresh`).
- [config.rs](config.rs) — análise sintática (AST via `tree-sitter`) de `vite.config.*` e inserção preservando os bytes originais.
- [install.rs](install.rs) — escolha nativa de gerenciador (`npm` ou `pnpm`), flags sem scripts de instalação e versão compatível do plugin.
- [tests.rs](tests.rs) — testes unitários de AST/gerenciador e teste integrado `setup_and_edit_a_live_react_component` (`pnpm test:fast-refresh`).

## Invariantes críticos

- **Análise puramente sintática (`config.rs`, enforced via Semgrep):** nunca importe, avalie ou execute código do repositório alvo; nunca use `std::process::Command` em `config.rs`.
- **Preservação de fonte (`config.rs`):** insira texto somente em fronteiras de AST, preservando formatação, outros plugins e opções existentes. Em configurações dinâmicas, HMR desativado ou gerenciadores conflitantes, oriente a revisão manual em vez de tentar reescrever.
- **Plano fechado no lado nativo (`mod.rs`, `install.rs`):** a interface aprova apenas a revisão do plano exibido; nunca aceite caminho de arquivo, executável, flag, faixa de versão do projeto ou trecho JavaScript vindo da UI.
- **Zero invocação de shell (`install.rs`, enforced via Semgrep):** execute o binário do gerenciador diretamente (`npm` ou `pnpm`), nunca via `sh`, `bash`, `zsh`, `cmd` ou `powershell`, e sempre desative scripts de instalação (`--ignore-scripts`). Procure o binário e monte o `PATH` com `dev_server::runner::resolve_manager_in`, que descarta as pastas do repositório.
- **Verificação contra concorrência:** se a configuração mudar no disco entre a inspeção e a aplicação, recuse aplicar e peça nova verificação.

## Validação e skill

Use a skill [`browser-visual-review`](../../../.agents/skills/browser-visual-review/SKILL.md) ao mexer neste módulo.

```bash
pnpm test:rust
pnpm test:fast-refresh
```
