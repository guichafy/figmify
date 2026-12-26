---
name: browser-visual-review
description: >-
  Protocolo para alterações em Chrome isolado, CDP, aba compartilhada de Code,
  comparação visual 1x, captura de prévias ou configuração de Fast Refresh em
  src-tauri/src/browser/, src-tauri/src/fast_refresh/ e src/agent/. Use sempre
  que modificar CodeBrowser, visual_review, visual_diff, comparison.js ou
  FastRefresh.
---

# Alterar navegador integrado, comparação visual ou Fast Refresh

Guia de segurança e regressão para o pipeline de validação visual em Code ([src-tauri/src/browser/AGENTS.md](../../../src-tauri/src/browser/AGENTS.md), [src-tauri/src/fast_refresh/AGENTS.md](../../../src-tauri/src/fast_refresh/AGENTS.md) e [src/agent/AGENTS.md](../../../src/agent/AGENTS.md)).

## Checklist de invariantes antes de editar

1. **Fronteira nativa do navegador (`src-tauri/src/browser/`):**
   - Mantenha porta CDP e executável do Chrome apenas no Rust; o frontend só envia ID opaco e `BrowserAction`.
   - Preserve validação de URL local (`localhost`, `127.0.0.1`, `[::1]` com porta explícita), bloqueio das portas `1420` e CDP, e teto de 8.192 bytes na URL completa.

2. **Leitura separada de ações:**
   - Refazer uma captura, aguardar ativação da página ou recuperar imagem após falha **nunca** pode repetir cliques, navegação ou recarga.
   - Em [src/agent/CodeBrowser.tsx](../../../src/agent/CodeBrowser.tsx), preserve o backoff `0,5 s → 1 s → 2 s`, pausa quando oculto e botão manual **Tentar novamente** sem encerrar a sessão do agente.

3. **Seletor visual de elementos (`inspect.rs`, `inspect.js`, `CodeBrowser.tsx`):**
   - A inspeção em **Inspecionar e corrigir** é estritamente somente leitura: desenhe o destaque em overlay React sem mutar o DOM do site, nunca dispare cliques/teclas/cola na página ao escolher um elemento, pause a rolagem após a escolha (para preservar a moldura e **Subir ao pai**), sanitize caminhos de origem relativos ao repositório e nunca leia valores de campos de entrada sensíveis.

4. **Comparação visual e estabilização (`comparison.rs`, `comparison.js`, `visual_review.rs`, `visual_diff.rs`):**
   - A referência DOM/SVG do Canvas roda exclusivamente no Chrome offline isolado sem scripts nem rede; nunca injete o desenho na aba compartilhada.
   - Sempre restaure scroll e animações da aba ao fim da medição (inclusive em erro ou cancelamento).
   - Mantenha a detecção de instabilidade (≥ 100 ms → `AppError::UnstableComparison`) e o limite de 6 chamadas MCP em `Gate`.
   - Preserve o critério de prévia salva (`finish_preview`): exige mudança real no digest dos arquivos do repositório e edição ACP ou mudança real de pixels.

5. **Segurança do Fast Refresh (`src-tauri/src/fast_refresh/`):**
   - [config.rs](../../../src-tauri/src/fast_refresh/config.rs) analisa apenas AST (sem executar código do repo nem usar `Command`).
   - [install.rs](../../../src-tauri/src/fast_refresh/install.rs) decide binário (`npm`/`pnpm`), `--ignore-scripts` e plugin compatível no lado nativo, sem invocar shell (`sh`/`bash`/`zsh`/`cmd`) nem aceitar input da UI.

## Validação obrigatória

```bash
pnpm test:agent
pnpm test:rust
```

Testes reais com Chrome/Fast Refresh (não rodam em `pnpm test:ci`; execute conforme a área alterada):

```bash
# Ao alterar browser/, code_browser, comparison, visual_review ou visual_diff (requer Google Chrome)
pnpm test:browser

# Ao alterar fast_refresh/ (requer npm, pnpm, internet e Chromium)
pnpm test:fast-refresh
```

Se houver mudança em `src/agent/` ou comandos Tauri, valide também `pnpm check:harness`, `pnpm build` e `pnpm test:studio`.
