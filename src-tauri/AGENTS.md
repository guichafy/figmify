# src-tauri — Backend Rust e Tauri v2

Guia transversal para o crate `figmify_lib` ([Cargo.toml](Cargo.toml)) e a camada Tauri em [src/lib.rs](src/lib.rs).

## Estrutura da raiz de `src/`

A raiz de `src-tauri/src/` mantém apenas a infraestrutura do crate:

- [src/main.rs](src/main.rs) — entrada do binário (inclui modo `--acp-mock-agent` e servidor MCP stdio).
- [src/lib.rs](src/lib.rs) — `ManagedAppState`, ciclo de vida Tauri, `generate_handler!` e coordenação de comandos (com testes de turno/cancelamento em [src/prompt_tests.rs](src/prompt_tests.rs)).
- [src/error.rs](src/error.rs) — `AppError` e `AppResult<T>` serializados como texto para a interface.
- [src/fs_atomic.rs](src/fs_atomic.rs) — `write_atomic` e `replace_file` (substituição via arquivo temporário + `persist`).

Fora de `src/`, [templates/web/](templates/web) guarda os arquivos do app que **Criar projeto** grava, embutidos no binário. As regras estão em [src/workspace/AGENTS.md](src/workspace/AGENTS.md).

Todo novo módulo de domínio deve viver em sua própria pasta `src/<dominio>/mod.rs` (ou dentro de um domínio existente), nunca como arquivo solto na raiz.

## Contratos obrigatórios

1. **Erros:** comandos Tauri falíveis retornam `AppResult<T>` com mensagem clara para a interface em português do Brasil quando voltada ao usuário.
2. **Registro de comandos:** todo `#[tauri::command]` deve ser registrado em `tauri::generate_handler!`, em [src/lib.rs](src/lib.rs), refletido em [src/lib/tauri.ts](../src/lib/tauri.ts) e validado com `pnpm check:harness`. Use a skill [`tauri-ipc-command`](../.agents/skills/tauri-ipc-command/SKILL.md).
3. **Thread principal:** no Tauri v2, comandos sem `async` bloqueiam a UI. Novos comandos que façam I/O, parsing ou processamento pesado devem ser `async` usando `tokio::task::spawn_blocking`.
4. **Gravação segura:** para `.fig`, exportações e arquivos existentes do usuário, use `crate::fs_atomic::write_atomic`. Para arquivos dentro do repositório alvo, use `crate::acp::files::write_scoped_file` ou `scoped_entry` (rejeita travessia de diretórios e symlinks).
5. **Permissões e CSP do Tauri:** novas APIs de plugins Tauri exigem entrada em [capabilities/default.json](capabilities/default.json). Preserve a política CSP ativa em [tauri.conf.json](tauri.conf.json) (nunca volte para `"csp": null`) e valide alterações com `tests/studio/csp.spec.mjs`.
6. **Fechamento no macOS:** preserve `install_quit_through_window` em [src/lib.rs](src/lib.rs) para que `⌘Q` feche a janela e acione a confirmação de alterações não salvas.
7. **Sem `cargo fmt` global:** rode `rustfmt` apenas nos arquivos alterados e revise o diff.

## Validação

```bash
pnpm test:rust
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored
pnpm check:harness
```
