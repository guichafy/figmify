# src/prototype — Editor e Reprodutor de Protótipos Navegáveis

Interface para configurar ligações de protótipo entre telas/variantes e reproduzir o fluxo interativo sem alterar o documento `.fig`.

## Mapa do módulo

- [PrototypePanel.tsx](PrototypePanel.tsx) — aba **Protótipo**: criação/edição de ligações (`Ir para uma tela`, `Voltar`, `Trocar variante`), gatilhos, transições e marcação de início de fluxo (`flowStartingPoints`).
- [PrototypePlayer.tsx](PrototypePlayer.tsx) — reprodutor modal sobre [../canvas/DomSvgRenderer.tsx](../canvas/DomSvgRenderer.tsx) com destaque de áreas clicáveis, navegação por teclado (`Tab`, `Enter`, `Esc`), reinício e respeito a `prefers-reduced-motion`.
- [usePrototypeInput.ts](usePrototypeInput.ts) — hook de gestos (arraste com limiar de 8 px, hover, press, intervalos temporizados e foco de teclado).
- [LiveControls.tsx](LiveControls.tsx) — controles acessíveis das instâncias shadcn com estado temporário no reprodutor.

## Invariantes críticos

- **Reprodução somente leitura:** reproduzir o protótipo, trocar variantes durante o playback ou reiniciar o fluxo **nunca** pode mutar o documento `.fig` nem marcar o arquivo como `dirty`.
- **Lógica de máquina de estados em `src/lib/`:** regras de navegação, resolução de destinos na mesma página, troca de variantes com preservação de overrides e cálculo de gestos ficam em [../lib/prototype.ts](../lib/prototype.ts) e [../lib/interactive.ts](../lib/interactive.ts), testadas diretamente no Node (`tests/prototype.test.mjs` e `tests/interactive.test.mjs`). Mantenha os componentes React finos.
- **Acessibilidade e movimento reduzido:** preserve navegação por `Tab`/`Enter`/`Esc` e desative animações de transição quando o sistema preferir movimento reduzido.
- **Interações não editáveis do Figma:** preserve links importados com overlays, variáveis ou condições sem sobrescrever seu `source` no backend (`src-tauri/src/figma/prototype/mod.rs`).

## Validação

```bash
pnpm test
pnpm build
pnpm test:studio
```
