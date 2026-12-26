# src-tauri/src/dev_server — Detecção e Ciclo de Vida do Servidor Local

Detecta servidores Node/JS no repositório selecionado (Vite, Next.js, Astro, React Router, Remix, Nuxt, SvelteKit, Angular, CRA, Rsbuild, Parcel, Webpack e scripts `dev`/`start`/`serve`, inclusive workspaces) e gerencia instalação, início, parada, reinício e saída sanitizada na aba **Code**.

## Mapa do módulo

- [mod.rs](mod.rs) — `DevServerManager`, ciclo de vida assíncrono, eventos `dev-server:updated`, diagnóstico e comandos Tauri (`dev_server_state`, `start_dev_server`, `stop_dev_server`, `restart_dev_server`, `resolve_dev_server_conflict`, `clear_dev_server_logs`, `project_environment`, `run_project`, `install_dependencies`).
- [run.rs](run.rs) — sequência única cancelável de instalação + início do servidor (`DevServerStatus::Installing`).
- [detect.rs](detect.rs) — análise puramente estática de `package.json`, lockfiles, workspaces e `vite.config.*` via `scoped_entry`.
- [dependencies.rs](dependencies.rs) — verificação estática das dependências instaladas (`Ready`, `Missing`, `Outdated`, `Unknown`).
- [revision.rs](revision.rs) — hash dos manifestos, workspaces, configurações de gerenciador e lockfiles que definem a instalação.
- [install.rs](install.rs) — `InstallPlan`, argumentos fixos por gerenciador e aprovação em `dev.figmify.app/install-trust-v1.json`.
- [environment.rs](environment.rs) — verificação de Node.js, gerenciador e Google Chrome (`EnvironmentReport`).
- [runner.rs](runner.rs) — resolução segura de `pnpm`/`npm`/`yarn`/`bun` fora do repositório, execução sem shell, `PATH` filtrado, normalização de URLs, redação de segredos e encerramento por grupo de processos.
- [conflict.rs](conflict.rs) — diagnóstico de porta ocupada, validação do Vite local e identificação do processo Node.js.
- [trust.rs](trust.rs) — ledger de aprovação em `dev.figmify.app/dev-server-trust-v1.json` sob `lock_ledgers`/`write_ledger` (apenas hashes SHA-256 e timestamps).
- [tests.rs](tests.rs) e [run_tests.rs](run_tests.rs) — testes unitários e testes de instalação com `npm` falso sincronizados por arquivos/travas (sem sleeps).

## Invariantes críticos

- **Análise estática sem execução (`detect.rs`, `dependencies.rs`, `environment.rs`):** leia o repositório apenas via `crate::acp::files::scoped_entry` (única exceção: `dependencies.rs` em `node_modules` se o destino canônico ficar dentro do repositório). `environment.rs` roda `--version` em pasta temporária com `PATH` filtrado, `COREPACK_ENABLE_NETWORK=0` e limite de 5 s, sem abrir Chrome.
- **Zero shell e plano fechado (`mod.rs`, `runner.rs`):** a UI envia apenas `targetId` + `revision` + `trust` (ou identificador descartável de conflito + `connect`/`restart`). Todo processo nasce em `runner::manager_command` (impede `.corepack.env`, filtra pastas do repositório do `PATH`, sem `sh`/`bash`/`cmd`).
- **Aprovações separadas e exatas (`trust.rs`, `install.rs`, `revision.rs`):** instalação e script têm ledgers independentes e exigem revisão completa/exata (incluindo `pre`/`post`, `InstallStore::pending/allow/renew` para a CLI do shadcn e busca de arquivos por caminho exato contra equivalência Unicode no APFS).
- **Travas e cancelamento determinístico (`mod.rs`, `run.rs`):** comece comandos de início por `DevServerManager::enter` e chame `refuse_if_stopped` antes de `begin`, `conflict::release` e de cada processo. `ManagedAppState::node_modules` tem um único escritor via `try_lock`. `stop_for_repo_change` mantém `op_lock` até a troca do workspace concluir. `install_finished` só é `true` em `Stopped` de uma instalação sem início concluída com sucesso.
- **Isolamento de processos e privacidade (`runner.rs`, `conflict.rs`):** servidores gerenciados rodam em `process_group(0)` (`SIGTERM` → `SIGKILL` ao trocar projeto/repositório ou sair); Vite externo nunca vira `RunningProcess` e permanece vivo ao desconectar/sair. Trocar Design System ou ACP preserva o servidor. Redija segredos/ANSI nos logs e nunca salve caminhos ou scripts em texto puro nos ledgers.

Para detalhes completos de locks, `run.rs`, `InstallStore` e Vite externo, leia [concurrency-and-trust.md](../../../.agents/skills/dev-server-and-run-project/references/concurrency-and-trust.md).

## Validação e skill

Use a skill [`dev-server-and-run-project`](../../../.agents/skills/dev-server-and-run-project/SKILL.md) ao alterar este módulo.

```bash
pnpm test:rust
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored
pnpm check:harness
```
