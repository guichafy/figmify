# tests — Suítes Automatizadas e Contratos de Teste

Concentra os testes unitários TypeScript/Node, os testes E2E da interface (Playwright + IPC simulado), o catálogo de componentes e os testes das regras do Semgrep.

## Mapa do diretório

- `tests/*.test.mjs` — testes unitários executados por `pnpm test` via `node --experimental-strip-types --test`, importando módulos `.ts` diretamente de `src/lib/`, `src/agent/` e dos modelos em `src-tauri/templates/web/`.
- `tests/studio/` — suíte Playwright (`pnpm test:studio`) contra `dist/` nos viewports `1100 × 700` e `1440 × 900`, servida com a CSP de `src-tauri/tauri.conf.json` via [studio/app.mjs](studio/app.mjs) (validada por [studio/csp.spec.mjs](studio/csp.spec.mjs)) e com o mock de IPC em [studio/tauri.mjs](studio/tauri.mjs).
- [studio/shadcn-canvas.spec.mjs](studio/shadcn-canvas.spec.mjs) — biblioteca e temas do Canvas. A jornada `select_compare_customize_save_reopen` cobre seleção, comparação, correção de contraste, cópia, cancelamento, aplicação e reabertura em Radix UI e Base UI. A referência de medidas e cores [shadcn-metrics.json](studio/shadcn-metrics.json) é conferida pelo teste Rust `style_metrics_follow_native_kit`.
- [studio/component-catalog.spec.mjs](studio/component-catalog.spec.mjs) — componentes, templates, inspetor Vite e vínculos de cor. O app temporário de [live-react.mjs](studio/live-react.mjs) também verifica a prévia de tema em um componente real, incluindo a atualização de exports e o descarte dos estilos.
- [studio/design-start.spec.mjs](studio/design-start.spec.mjs) — páginas e cores de um design importado e a sequência de telas no agente (`window.designPlan`, `window.agentError`).
- [studio/run-project.spec.mjs](studio/run-project.spec.mjs) e [studio/new-project.spec.mjs](studio/new-project.spec.mjs) — **Rodar projeto** e criação de projetos, com IPC simulado. Quem instala e abre os apps gerados é [scripts/test-web-app.mjs](../scripts/test-web-app.mjs), chamado por `pnpm test:template`.
- `tests/semgrep/` — casos positivos (`// ruleid:`) e negativos (`// ok:`) para `.semgrep/project.yml` (`pnpm test:semgrep`).

## Regras obrigatórias

1. **Contrato de mock IPC (`tests/studio/tauri.mjs`):** qualquer comando Tauri acionado pela interface durante um teste Playwright precisa estar simulado em [studio/tauri.mjs](studio/tauri.mjs); comandos não simulados falham o teste propositalmente.
2. **Build antes de Playwright Studio:** `tests/studio/` serve o conteúdo compilado de `dist/`. Ao rodar `playwright test` diretamente com `-g`, execute `pnpm build` antes (o script `pnpm test:studio` já faz isso).
3. **Sem regenerar referências para "fazer passar":** nunca atualize fixtures em `src-tauri/tests/fixtures/figma/` para silenciar um teste quebrado; atualize apenas após mudança estrutural intencional seguindo [docs/testes-e-qualidade.md](../docs/testes-e-qualidade.md).
4. **Restrições do Node strip-types:** módulos importados por `tests/*.test.mjs` devem evitar `enum`, `namespace` e JSX, usar `import type` e incluir extensão `.ts` nos imports de valores.
5. **Regras Semgrep sempre testadas:** toda nova regra em [.semgrep/project.yml](../.semgrep/project.yml) deve ter pelo menos um caso `ruleid` e um caso `ok` em `tests/semgrep/`.

## Validação e skill

Use a skill [`studio-e2e-test`](../.agents/skills/studio-e2e-test/SKILL.md) ao criar ou alterar testes de interface.

```bash
pnpm test
pnpm test:studio
pnpm test:semgrep
pnpm check:harness
```
