---
name: figma-roundtrip-change
description: >-
  Protocolo seguro para alterar o parser .fig, codec Kiwi, serialização
  round-trip, clipboard do Figma, instâncias aninhadas, protótipos, recuperação
  de imagens ou IR em src-tauri/src/figma/. Use sempre que mexer em leitura,
  gravação, exportação ou compatibilidade com arquivos .fig.
---

# Alterar leitura, round-trip ou clipboard `.fig`

Fluxo de engenharia para evoluir o domínio [src-tauri/src/figma/](../../../src-tauri/src/figma/AGENTS.md) preservando compatibilidade offline e lossless com o Figma Desktop/Web.

## Pré-condições

Leia [src-tauri/src/figma/AGENTS.md](../../../src-tauri/src/figma/AGENTS.md) e o comentário `//!` do arquivo que você vai alterar.

## Regras de execução

1. **Verifique o limite offline:**
   - Jamais introduza `reqwest`, chamadas HTTP, tokens ou `api.figma.com` em `src-tauri/src/figma/`.
   - Imagens ausentes são resolvidas exclusivamente a partir de arquivos `.fig` locais ([image_recovery.rs](../../../src-tauri/src/figma/image_recovery.rs)), sem cache externo.

2. **Preserve o round-trip lossless:**
   - Ao salvar um `.fig` existente em [roundtrip/mod.rs](../../../src-tauri/src/figma/roundtrip/mod.rs), mantenha intactos `KiwiSchema`, campos não modelados na IR, `NodeChange` não alterados, `blobs`, `images/*` e `thumbnail.png`.
   - Ao gravar em disco ([roundtrip/mod.rs](../../../src-tauri/src/figma/roundtrip/mod.rs) ou [exporter.rs](../../../src-tauri/src/figma/exporter.rs)), use `crate::fs_atomic::write_atomic`.

3. **Cheque os três contratos frágeis antes de concluir:**
   - **Instâncias aninhadas ([roundtrip/variants/mod.rs](../../../src-tauri/src/figma/roundtrip/variants/mod.rs)):** `INSTANCE` não emite filhos na wire; edições internas vão em override paths referenciando o mestre no canvas interno.
   - **Protótipos ([prototype/mod.rs](../../../src-tauri/src/figma/prototype/mod.rs)):** preserve o objeto Kiwi original em `source`, alterando só campos `EDITABLE`, e nunca converta ligações herdadas de componente em override.
   - **Texto editável ([text_layout.rs](../../../src-tauri/src/figma/text_layout.rs)):** preserve glifos originais quando texto e métricas não mudaram; recalcule `derivedTextData` com Inter 3.19 quando mudarem.

4. **Cubra regressão sem regenerar fixtures:**
   - Escreva testes unitários/de integração cobrindo o cenário (ex.: `editar → desfazer → salvar` mantendo campos não modelados, ou round-trip de clipboard).
   - **Nunca** execute `pnpm fixtures:figma` para fazer um teste quebrado passar. Só regenere `src-tauri/tests/fixtures/figma/` mediante pedido explícito de mudança intencional nos exemplos.

5. **Valide o domínio completo:**

```bash
pnpm test:figma
pnpm test:rust
pnpm test
```

Se a mudança afetar renderização visual (máscaras, gradientes, texto, imagens), rode também `pnpm test:studio`.
