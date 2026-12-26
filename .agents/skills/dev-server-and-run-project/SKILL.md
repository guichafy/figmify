---
name: dev-server-and-run-project
description: >-
  Protocolo seguro para alterar detecção estática, instalação de dependências,
  aprovação por hash, ciclo de vida de servidor local, conflitos de porta/Vite
  externo e fluxo Rodar projeto em src-tauri/src/dev_server/, src/agent/ e
  src/shell/RunProject.tsx.
---

# Alterar servidor local (`dev_server`) e **Rodar projeto**

Garante isolamento de processos, concorrência determinística e aprovações seguras ao evoluir [src-tauri/src/dev_server/](../../../src-tauri/src/dev_server/AGENTS.md), [useDevServer.ts](../../../src/agent/useDevServer.ts), [useRunProject.ts](../../../src/agent/useRunProject.ts) e [RunProject.tsx](../../../src/shell/RunProject.tsx).

## Antes de editar

Leia [src-tauri/src/dev_server/AGENTS.md](../../../src-tauri/src/dev_server/AGENTS.md), [src/agent/AGENTS.md](../../../src/agent/AGENTS.md) e, quando mexer em locks, aprovações, instalação ou reconexão externa, consulte [references/concurrency-and-trust.md](references/concurrency-and-trust.md).

## Checklist de invariantes

1. **Detecção 100% estática (`detect.rs`, `dependencies.rs`, `environment.rs`):**
   - Leia arquivos do repositório apenas via `crate::acp::files::scoped_entry` (rejeita links simbólicos e travessia). Única exceção: `dependencies.rs` em `node_modules` se o destino canônico ficar dentro do repositório.
   - Nunca execute código do repositório durante detecção ou checagem de ambiente. `environment.rs` roda `--version` em pasta temporária, sem pastas do repositório no `PATH`, com `COREPACK_ENABLE_NETWORK=0` e limite de 5 s.

2. **Execução direta sem shell (`runner.rs`):**
   - Todo processo de gerenciador (`pnpm`/`npm`/`yarn`/`bun`) nasce em `runner::manager_command` (bloqueia `.corepack.env` e descarta pastas do repositório do `PATH`). Nunca invoque `sh`, `bash`, `zsh`, `cmd` ou `powershell`.
   - A UI envia apenas `targetId` + `revision` + `trust` (ou identificador descartável de conflito + `connect`/`restart`), nunca comando livre, PID ou porta.

3. **Travas e cancelamento (`mod.rs`, `run.rs`):**
   - Todo comando que inicia algo passa por `DevServerManager::enter` e chama `refuse_if_stopped` antes de `begin`, `conflict::release` e de cada processo.
   - `ManagedAppState::node_modules` tem um único escritor (instalação, Fast Refresh, CLI/skills ou agente de Code): use sempre `try_lock`, nunca aguarde bloqueando.
   - `stop_for_repo_change` devolve `op_lock`, que precisa ficar retido até a troca do workspace concluir.

4. **Frontend sem corridas (`useDevServer.ts`, `useRunProject.ts`, `runProject.ts`):**
   - Após todo `await`, confira `visit.hasLeft()` / `dropped(item)` antes de mutar estado, abrir aba ou salvar preferência.
   - Continue **Rodar projeto** após `Stopped` somente quando `installFinished` vier verdadeiro do backend (nunca infira sucesso pelo plano `Ready`).
   - Mantenha `runProject.ts` e `devServer.ts` compatíveis com `node --experimental-strip-types` (sem JSX, sem `enum`, usando `import type` e extensão `.ts`).

## Validação obrigatória

```bash
pnpm test:rust
pnpm test:agent
pnpm build
pnpm test:studio
pnpm check:harness
```

Para cobrir `dev_server` com processos reais de `npm` falso e Vite externo no macOS:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib dev_server
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored
```
