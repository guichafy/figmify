# src/canvas — Motores de Renderização, Exportação e Índice Espacial

Implementa os renderizadores visuais do documento `.fig` (DOM/SVG e Skia/CanvasKit), exportação de ativos e primitivas geométricas de interação no Canvas.

## Mapa do módulo

- [DomSvgRenderer.tsx](DomSvgRenderer.tsx) — renderizador DOM/SVG usado no Canvas, nas miniaturas de projetos, na reprodução de protótipos e na geração da referência visual 1× para `visual_review`.
- [SkiaCanvasRenderer.tsx](SkiaCanvasRenderer.tsx) — renderizador acelerado por `canvaskit-wasm` (Skia).
- [tiles.ts](tiles.ts) — cache de tiles do Skia, invalidação por região, limite de memória e retomada após zoom.
- [renderer.ts](renderer.ts) — tipos e seleção/fallback de renderizador.
- [exporter.ts](exporter.ts) — exportação SVG/PNG a partir da árvore `FigNode` (usado também nos testes SSR via Vite em `tests/figmaClipboard.test.mjs`).
- [smartGuides.ts](smartGuides.ts) — cálculo de guias inteligentes de alinhamento ao mover/redimensionar camadas.
- [spatialIndex.ts](spatialIndex.ts) — `SpatialRTree` para hit-test e consultas espaciais rápidas no Canvas.

## Invariantes críticos

- **Paridade visual entre 3 pipelines:** mudanças em gradientes, máscaras, blend modes, linhas de texto, preenchimentos de imagem (`FILL`/`FIT`), traços (`strokeCap`/`strokeJoin`) ou rotações precisam manter consistência entre [DomSvgRenderer.tsx](DomSvgRenderer.tsx), [SkiaCanvasRenderer.tsx](SkiaCanvasRenderer.tsx) e [exporter.ts](exporter.ts). Reutilize as funções puras de [../lib/figmaGeometry.ts](../lib/figmaGeometry.ts) em vez de duplicar geometria.
- **Contorno das camadas:** vetores, roscas, fatias e arcos (`FigNode.arc`) saem de `layerPaths`, usada pelos três motores. `arc_path` em `src-tauri/src/figma/vectors.rs` desenha o mesmo contorno no SVG do backend.
- **Camadas espelhadas:** `FigNode.mirror` inverte a camada dentro da própria caixa, antes da rotação (`mirrorTransform`). `x`/`y` são sempre o canto da caixa em pé. Para converter uma posição da tela em coordenadas do pai, use `localPosition`, que considera os pais espelhados.
- **Preenchimentos:** desenhe todos os visíveis, de baixo para cima, com `visiblePaints`. Cores sólidas de textos e traços viram uma só com `flattenSolids` (`flat_color` no Rust). No motor Skia, as imagens ficam na mesma camada das formas; só os textos usam o canvas 2D de cima, e uma forma que cobre um texto o apaga dali. `tests/studio/rendering.spec.mjs` compara os pixels de Skia, DOM, PNG e SVG: acrescente ali os casos novos.
- **Linhas de texto:** Use as linhas e larguras de `layout_canvas_text` ([../lib/textLayout.ts](../lib/textLayout.ts)) no DOM, no Skia e na exportação. Na espera ou sem o backend, o navegador mede o texto e `layoutText` calcula as quebras. Textos com `autoWidth` só quebram onde a pessoa digitou. Nunca passe a largura máxima ao `fillText`: ela espreme as letras.
- **Máscaras alpha:** uma máscara recorta as camadas acima dela no mesmo container, não é desenhada como camada visível e não afeta camadas abaixo dela (`splitAtMask`). Valide alterações com `tests/studio/masks.spec.mjs` e `tests/figmaClipboard.test.mjs`.
- **Referência visual 1×:** [DomSvgRenderer.tsx](DomSvgRenderer.tsx) é a fonte da referência usada em **Comparar com Figma** e no comparador MCP; nunca injete estilos dependentes do tema da interface (`src/index.css`) na árvore renderizada do documento `.fig`.
- **Coordenadas do `.fig`:** confie nas caixas computadas pelo backend (`taffy` / `.fig`) e nunca reescreva a geometria silenciosamente durante o render.

## Validação

```bash
pnpm test
pnpm build
pnpm test:studio
```
