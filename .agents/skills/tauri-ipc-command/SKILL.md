---
name: tauri-ipc-command
description: >-
  Guia ponta a ponta para adicionar, renomear ou alterar comandos Tauri IPC no
  Figmify. Use quando criar ou modificar funções #[tauri::command] em Rust,
  wrappers em src/lib/tauri.ts, tipos compartilhados, permissões em
  capabilities/default.json ou mocks IPC em tests/studio/tauri.mjs.
---

# Adicionar ou alterar comando Tauri IPC

Procedimento padronizado para manter Rust, TypeScript, permissões Tauri e mocks do Playwright sincronizados sem violar os guardrails do projeto.

## Antes de editar

Leia [src-tauri/AGENTS.md](../../../src-tauri/AGENTS.md) e [src/AGENTS.md](../../../src/AGENTS.md).

## Passo a passo

1. **Implemente o comando no módulo de domínio correto em Rust:**
   - Prefira colocar o comando no módulo do domínio (`src-tauri/src/<dominio>/...`) ou em [src-tauri/src/lib.rs](../../../src-tauri/src/lib.rs) apenas quando coordenar múltiplos domínios.
   - Retorne `AppResult<T>` usando `AppError` ([src-tauri/src/error.rs](../../../src-tauri/src/error.rs)) com mensagens em português do Brasil quando forem exibidas ao usuário.
   - Para qualquer operação com I/O, parsing, rede local ou cálculo pesado, declare `async fn` e use `tokio::task::spawn_blocking` para não travar a thread principal.
   - Se o comando ler ou gravar no repositório alvo, passe o caminho por `crate::acp::files`. Se gravar arquivos da pessoa (`.fig`, exportações), use `crate::fs_atomic::write_atomic`.

2. **Registre o comando em `generate_handler!`:**
   - Em [src-tauri/src/lib.rs](../../../src-tauri/src/lib.rs), adicione o caminho completo do comando dentro de `tauri::generate_handler![...]` (ex.: `workspace::template_studio::meu_comando` ou `browser::code_browser::meu_comando`).

3. **Atualize permissões Tauri (se usar plugin novo):**
   - Caso utilize alguma API de plugin ainda não liberada, adicione a permissão mínima necessária em [src-tauri/capabilities/default.json](../../../src-tauri/capabilities/default.json).

4. **Exponha o wrapper tipado exclusivamente em `src/lib/tauri.ts`:**
   - Nunca importe `@tauri-apps/api/core`, `@tauri-apps/api/event` ou `@tauri-apps/api/window` em outro arquivo de `src/` (bloqueado pelo Semgrep em [.semgrep/project.yml](../../../.semgrep/project.yml)).
   - Adicione a função correspondente em [src/lib/tauri.ts](../../../src/lib/tauri.ts) e sincronize os tipos de entrada/saída em [src/types/index.ts](../../../src/types/index.ts) (ou no módulo da área, como `src/agent/browser.ts`), conferindo `#[serde(rename_all = "camelCase")]`.

5. **Atualize o mock IPC do Playwright (quando exercitado pela UI):**
   - Se a interface puder acionar o comando durante os testes de studio, adicione o handler correspondente em [tests/studio/tauri.mjs](../../../tests/studio/tauri.mjs). Comandos sem simulação fazem o teste falhar intencionalmente.

6. **Valide toda a fronteira IPC:**

```bash
pnpm check:harness
pnpm build
pnpm test:rust
pnpm test:studio
```

Se tiver `uv` disponível, confirme também `pnpm lint:semgrep`.
