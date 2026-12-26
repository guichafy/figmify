# src-tauri/src/figma — Parser `.fig`, Kiwi, Round-Trip e IR

Domínio responsável por decodificar, inspecionar, exportar e gravar arquivos `.fig` e payload de clipboard do Figma 100% offline.

## Mapa do módulo

- [compact.rs](compact.rs) — dicionários de estilos e elementos da IR e saída Design-JSX.
- [lint.rs](lint.rs) — verificações de acessibilidade, estrutura e tokens compartilhadas pelo Canvas, MCP e CLI.
- [exporter/paints.rs](exporter/paints.rs) — preenchimentos do SVG nativo e imagens incorporadas para a CLI, com limites de tamanho e pixels.
- [cli.rs](cli.rs) e [query.rs](query.rs) — comandos sem janela para arquivos locais e consultas estruturais paginadas.
- [kiwi.rs](kiwi.rs) — codec binário dinâmico Kiwi (varint, ZigZag, float32 rotacionado, descompressão Zstd/DEFLATE/Zlib) e extração `fig-kiwi`.
- [shared.rs](shared.rs) — ponteiros compartilhados com cópia na escrita para páginas, camadas e conjuntos de IDs do histórico.
- [parser.rs](parser.rs) — leitura de `.fig` (ZIP + `canvas.fig`) e clipboard, preservação de `RawFigArchive` e resolução cruzada entre documentos. `preserve_mode_alias` mantém vínculos de medidas no documento e de cores entre coleções locais com vários modos no destino.
- [roundtrip/mod.rs](roundtrip/mod.rs) e [roundtrip/variants/mod.rs](roundtrip/variants/mod.rs) — gravação lossless de `.fig` e exportação para clipboard do Figma, incluindo instâncias aninhadas e caminhos de override.
- [compat.rs](compat.rs) — SHA-1 de imagens, codificador PNG puro, `meta.json` e normalização de `NodeChange` para importação real no Figma Desktop/Web.
- [prototype/mod.rs](prototype/mod.rs) — leitura e gravação de `prototypeInteractions` e `flowStartingPoints`.
- [fonts.rs](fonts.rs) — levantamento de fontes locais, equivalentes e Inter embutida. Nunca trate nomes de fontes como caminhos.
- [text_layout.rs](text_layout.rs) — métricas do Canvas e reconstrução de `derivedTextData`, com runs bidirecionais e contornos.
- [vectors.rs](vectors.rs) — decodificação binária de `commandsBlob` e `vectorNetworkBlob`.
- [image_recovery.rs](image_recovery.rs) — recuperação de imagens ausentes a partir de arquivos `.fig` locais.
- [screens.rs](screens.rs) — única regra do backend para dizer quais quadros são telas (`screens`) e quais tokens elas mostram (`tokens_in_use`). O tamanho aceito é o mesmo de `src/lib/startScreen.ts`.
- [css.rs](css.rs) — única regra para gravar nomes e valores de tokens em CSS: só fica sem aspas o texto inteiro formado por partes conhecidas (palavras, números, cores, strings e funções da lista). Para aceitar um valor novo, amplie a lista e os testes; não crie exceções para textos que quebram o build. Em `url()`, só ficam sem aspas endereços externos, `data:` e `#fragmento`: o Vite procura no projeto o arquivo de qualquer outro. No `@theme`, `--breakpoint-*` e `--container-*` só entram com uma medida, porque o Tailwind os escreve em `@media` e `@container`; os demais valores ficam em `:root`.
- [ir_outline.rs](ir_outline.rs) — descrição resumida da IR para telas que não cabem no pedido ao agente (`PROMPT_LIMIT`): repetições descritas uma vez com os valores que mudam, ícones sem vetores internos e lista de seções. Nunca termina no meio de uma camada.
- [ir.rs](ir.rs), [tokens.rs](tokens.rs), [exporter.rs](exporter.rs) — IR semântica + auditoria de cobertura DS (com propriedades nativas `component_props` e classificação de não mapeados), extração de tokens em 3 níveis (Variables com `VARIABLE_ALIAS` e Modes → Styles `FILL`/`TEXT` → valores observados das camadas) com exportação W3C DTCG/CSS/Tailwind v4/`shadcn_css` (`@theme inline`) e exportação PNG/SVG/PDF.
- [shadcn_kit/mod.rs](shadcn_kit/mod.rs) — gerador 100% offline de `Biblioteca.ds.fig` (`variables.rs`, `icons.rs`, `components.rs`, `templates.rs`): coleções `Theme` (Light/Dark, 32 tokens) e `Style` (8 estilos `Vega`..`Rhea`), 32 ícones vetoriais Lucide, 20 `ComponentSet`s com propriedades `VARIANT`/`BOOLEAN`/`TEXT`/`INSTANCE_SWAP` e telas de exemplo com instâncias reais.
- [sample.rs](sample.rs), [showcase.rs](showcase.rs) — geradores sintéticos de demonstração e testes.
- [grid.rs](grid.rs) — leitura e gravação das trilhas de Grid e das posições das células.

## Invariantes críticos

- **100% offline (enforced via Semgrep):** nunca use `reqwest`, chamadas HTTP ou `api.figma.com` neste módulo.
- **Limites de carga e descompressão (`parser.rs`, `kiwi.rs`):** preserve os tetos contra expansão excessiva (1 GiB descompactado no ZIP, 512 MiB no bloco de dados, 16 MiB no schema e ~2 GiB em memória após decodificação). Nunca trate blocos corrompidos como dados sem compressão nem aceite valores Kiwi que não consomem bytes.
- **Round-trip lossless:** ao salvar um `.fig` importado, preserve `KiwiSchema`, campos de topo do `Message`, `NodeChange` intactos, `images/*` e `thumbnail.png`; patcheie apenas nós realmente mutados, criados ou excluídos.
- **Instâncias no formato do Figma (`roundtrip/variants/mod.rs`):** na serialização Kiwi, um `INSTANCE` não carrega filhos diretos; seus descendentes vivem no mestre em um canvas interno e overrides são endereçados por caminhos de `overrideKey`. Na leitura, `expand_instances` abre as páginas antes da biblioteca interna, e cada parte tem o próprio limite de camadas. Instâncias que ficarem fechadas entram em `closed_instances`, para a interface avisar. O ID de uma camada interna vem do caminho dela (instância e chaves de override), e a leitura segue a ordem do arquivo: percorrer um `HashMap` para montar listas muda IDs e tokens a cada abertura.
- **Protótipos (`prototype/mod.rs`):** toda ligação preserva o payload Kiwi original em `source`. Apenas campos em `EDITABLE` são modificados para não destruir overlays, condições e springs criados no Figma. Ligações herdadas de um componente nunca devem virar override automático.
- **Estilo de texto compartilhado (`styleIdForText`):** o Figma desenha a tipografia do estilo, mesmo que a camada ou a instância tenha outros valores salvos. A leitura resolve o estilo e guarda a referência em `shared_style`; só uma mudança de tipografia desvincula o texto.
- **Posição da camada (`Placement`):** leia e grave a matriz do Figma só por `Placement::read` e `Placement::matrix`. `FigNode.x`/`y` guardam o canto da caixa em pé; em camadas espelhadas (`mirror`) ele não é o ponto `m02`/`m12` do arquivo.
- **Texto editável (`text_layout.rs`):** o Figma Desktop renderiza `TEXT` colado a partir de `derivedTextData`; reaproveite glifos originais quando texto e métricas não mudaram e recalcule com a mesma resolução de fontes de `layout_canvas_text` quando mudarem.
- **Recuperação de imagens (`image_recovery.rs`):** leia pixels apenas de arquivos `.fig` locais abertos ou do `.fig` de origem escolhido; nunca crie cache em disco nem reutilize uma colagem anterior.
- **Gravação atômica:** [roundtrip/mod.rs](roundtrip/mod.rs) e [exporter.rs](exporter.rs) devem gravar via `crate::fs_atomic::write_atomic`.
- **Fixtures protegidas:** nunca regenere `src-tauri/tests/fixtures/figma/*` para fazer um teste passar.

## Validação e skill

Use a skill [`figma-roundtrip-change`](../../../.agents/skills/figma-roundtrip-change/SKILL.md) ao alterar este módulo.

```bash
pnpm test:figma
pnpm test:rust
```
