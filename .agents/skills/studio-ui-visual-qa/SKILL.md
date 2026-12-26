---
name: studio-ui-visual-qa
description: >-
  Procedimento para inspeção visual e depuração de layout da interface do
  Figmify (temas claro/escuro, CSP real, viewports 1100x700 e 1440x900) usando
  preview_* do T3 Code ou Chromium sobre o build local quando o usuário pedir
  revisão visual no navegador.
---

# QA visual da interface do Figmify no navegador

Padroniza a validação visual de alterações de UI sem depender do binário Tauri aberto e respeitando a política de CSP e os viewports oficiais.

## Quando ativar

Use **somente** quando o usuário pedir verificação/inspeção visual no navegador ou investigação de bug de layout/CSS na interface do Figmify. Não abra `preview_*` espontaneamente em tarefas comuns de código.

## Procedimento

1. **Compile a interface atualizada:**
   - Rode `pnpm build` para gerar `dist/` atualizado.
   - Para depuração rápida com HMR (sem mock de IPC nem CSP de produção), `pnpm dev` sobe na porta fixa `1420`.
   - Para reproduzir fielmente o ambiente do Studio com **CSP de `src-tauri/tauri.conf.json`** e **IPC simulado**, use o servidor de [tests/studio/app.mjs](../../../tests/studio/app.mjs) e o mock de [tests/studio/tauri.mjs](../../../tests/studio/tauri.mjs) (ou rode um spec focado do Playwright com `--headed` / screenshot em `test-results/`).

2. **Inspecione os cenários críticos:**
   - **Viewports obrigatórios:** `1100 × 700` (largura mínima do app, onde o painel do chat em Code fica fixo em `350 px`) e `1440 × 900`.
   - **Temas:** confira modo **claro** (padrão) e modo **escuro**; confirme que cores do documento `.fig` no Canvas nunca herdam variáveis de [src/index.css](../../../src/index.css).
   - **Console e CSP:** confirme zero erros de console e zero violações de Content Security Policy.
   - **Acessibilidade visual:** contraste de texto/bordas, foco visível por teclado (`Tab`/`Esc`) e ausência de overflow horizontal nas barras superiores e abas de **Code**.

3. **Ao usar `preview_*` (T3 Code):**
   - Verifique `preview_status` antes de abrir uma aba (`preview_open`), prefira locators de snapshot a coordenadas e feche a aba aberta ao terminar (a menos que o usuário peça para mantê-la).

4. **Feche com regressão automatizada:**

```bash
pnpm build
pnpm test:studio
```
