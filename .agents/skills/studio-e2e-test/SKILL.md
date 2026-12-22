---
name: studio-e2e-test
description: >-
  Guia para escrever, depurar e validar testes Playwright da interface em
  tests/studio/ usando o mock de IPC Tauri em tests/studio/tauri.mjs. Use ao
  adicionar fluxos de UI, diálogos de confirmação, navegação, máscaras ou
  protótipos em testes E2E.
---

# Escrever e rodar testes E2E do Studio (`tests/studio/`)

Procedimento para testar fluxos da interface em Chromium sem backend Rust ativo, preservando o contrato estrito do IPC simulado.

## Pré-condições

Leia [tests/AGENTS.md](../../../tests/AGENTS.md) e inspecione [tests/studio/app.mjs](../../../tests/studio/app.mjs), [tests/studio/tauri.mjs](../../../tests/studio/tauri.mjs) e um spec existente (ex.: [tests/studio/unsaved.spec.mjs](../../../tests/studio/unsaved.spec.mjs)).

## Passo a passo

1. **Sirva o app pelo helper com CSP (`tests/studio/app.mjs`) e mantenha o contrato IPC (`tests/studio/tauri.mjs`):**
   - Use [tests/studio/app.mjs](../../../tests/studio/app.mjs) para subir `dist/` com o cabeçalho CSP real de `src-tauri/tauri.conf.json`.
   - Todo comando Tauri chamado pela interface durante o cenário deve ter handler explícito em [tests/studio/tauri.mjs](../../../tests/studio/tauri.mjs).
   - Comandos desconhecidos falham o teste propositalmente — não adicione catch-all silencioso que mascare comandos ausentes.
   - Simule respostas com o mesmo formato `camelCase` serializado pelo Rust (`WorkspaceSnapshot`, `TransactionResponse`, etc.).

2. **Cubra os viewports e seletores resilientes:**
   - A configuração [tests/studio/playwright.config.mjs](../../../tests/studio/playwright.config.mjs) executa a suíte contra `dist/` nos viewports `1100 × 700` e `1440 × 900`.
   - Prefira seletores acessíveis (`getByRole`, `getByLabel`, `getByText` em português do Brasil conforme a UI) e evite `waitForTimeout` fixos.
   - Para fluxos de perda de dados ou modais, teste tanto a ação de cancelar (estado preservado) quanto confirmar (ação executada).

3. **Sempre compile `dist/` antes de rodar um spec isolado:**
   - `pnpm test:studio` já executa `pnpm build` antes do Playwright.
   - Para iterar em um único teste ou arquivo:

```bash
pnpm build
pnpm exec playwright test --config tests/studio/playwright.config.mjs -g "parte do nome"
```

4. **Validação final:**

```bash
pnpm test:studio
pnpm check:harness
```
