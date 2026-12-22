# Componentes interativos na reprodução: plano de implementação

> **Para agentes:** executar tarefa por tarefa com superpowers:executing-plans. Os passos usam caixas (`- [ ]`).

**Objetivo:** mostrar instâncias completas, inclusive dentro de outras, e reproduzir a troca de variantes com todos os gatilhos que ela usa.

**Arquitetura:** o Rust monta a árvore completa de cada instância e, ao salvar, converte as camadas montadas de volta em alterações por caminho. A reprodução é TypeScript puro: um mapa de variantes ativas gera uma cópia da tela, desenhada pelo mesmo `DomSvgRenderer`.

**Tecnologias:** Rust, Kiwi v101, React 19, TypeScript, CanvasKit, Playwright.

**Spec:** [fase 2](../specs/2026-12-21-prototipo-fase-2-design.md), etapas 4 e 5.

## Restrições globais

- Não fazer commit sem pedido. Não copiar o `.fig` do usuário nem dados dele para o repositório.
- A reprodução nunca envia operações de edição.
- Sem as propriedades novas, a saída do `DomSvgRenderer` continua idêntica.
- Textos em português; código, comentários e testes em inglês; `invoke` só em `src/lib/tauri.ts`.
- Não regenerar as referências de teste. Não rodar `cargo fmt` no projeto todo.

## Foco da revisão

1. Salvar sem editar um arquivo com componentes avulsos: nenhum nó muda e nenhum GUID virtual (sessão `20000000`) é gravado.
2. Componente que contém a si mesmo, direta ou indiretamente: a leitura termina e a instância fica sem camadas.
3. Trocar a variante de uma instância com texto ou imagem próprios: os dois continuam depois da troca.
4. Ponteiro parado sobre uma camada com “Ao passar o mouse”: a variante não fica alternando.
5. Fechar, reiniciar ou trocar de tela com um intervalo em andamento: o intervalo antigo não dispara.

## Tarefas

### 1. Montar e salvar instâncias dentro de instâncias

**Arquivos:** `src-tauri/src/figma/parser.rs`, `src-tauri/src/figma/roundtrip/variants.rs`, testes em `variants.rs`.

**Produz:** `expand_instances(pages, internal, raw, reader)`; caminhos `[chave da instância, chave da camada]` em `bind`.

- [x] Testes que falham: instância avulsa montada; instância em dois níveis com `fillPaints`, `name` e texto por caminho longo; `overriddenSymbolID`; componente recursivo; salvar sem editar é idêntico; editar camada interna grava caminho longo e reabre igual.
- [x] Indexar todos os `SYMBOL`, não só os de conjuntos, e montar em ordem: componente, alterações da instância interna, alterações da externa.
- [x] Em `update_saved_instances`, tratar componentes avulsos e gravar cada diferença modelada em relação ao componente montado.
- [x] Conferir com o arquivo real: 0 nós alterados ao salvar sem editar.

### 2. Duplicar e copiar mantendo a instância

**Arquivos:** `src-tauri/src/figma/roundtrip.rs`, `roundtrip/variants.rs`, `src-tauri/src/editor/components.rs`.

- [x] Teste que falha: duplicar, salvar e reabrir mantém `INSTANCE`, imagens e ligações.
- [x] Usar `INSTANCE` só com componente local e estrutura igual. Nos demais casos, continuar com `FRAME`.
- [x] Editar o componente atualiza as cópias internas sem criar alterações falsas.
- [x] **Copiar p/ Figma** mantém como instâncias as que estão dentro de outra e leva seus componentes, imagens, vetores e máscaras.

### 3. Altura de linha e máscaras

**Arquivos:** `parser.rs`, `roundtrip.rs`, `src/canvas/{DomSvgRenderer,SkiaCanvasRenderer}.tsx`, `src/canvas/exporter.ts`.

- [x] Testes que falham: `RAW` 1,4 em 18 px vira 25,2 px; `PERCENT` 100 é automático; `PIXELS` ou sem unidade não muda; salvar sem alterar preserva o objeto original.
- [x] A máscara recorta as camadas seguintes do mesmo grupo e não é desenhada, no DOM, no Skia com a sobreposição 2D e na exportação.

### 4. Trocar variantes na reprodução

**Arquivos:** criar `src/lib/interactive.ts`; `tests/interactive.test.mjs`.

**Produz:**
- `materialize(screen: FigNode, doc: Pages, variants: Record<string, string>): FigNode`
- `swapHost(screen: FigNode, layerId: string, destinationId: string, doc: Pages): string | null`

- [x] Testes que falham: a camada interna troca a instância que a contém; a própria instância troca a si mesma; textos, imagens e tamanho próprios continuam; IDs únicos com duas instâncias iguais; o documento original não muda; destino de outro conjunto não faz nada.

### 5. Gatilhos

**Arquivos:** `src/lib/prototype.ts`, `src/components/PrototypePlayer.tsx`, `src-tauri/src/figma/prototype.rs` (`timeoutMs`).

- [x] Resolver cada gatilho separadamente, subindo pelos ancestrais.
- [x] `ON_HOVER` e `ON_PRESS` desfazem a troca ao sair ou soltar, se ela ainda estiver ativa. `MOUSE_*` permanecem.
- [x] Intervalo por instância e variante ativa, cancelado em troca, navegação, reinício e fechamento.
- [x] Arrastar: limite de 8 px; vence o destino em que a camada arrastada mais se desloca na direção do gesto; o clique seguinte é ignorado.

### 6. Painel

**Arquivos:** `src/components/PrototypePanel.tsx`, `src-tauri/src/figma/prototype.rs`.

- [x] Criar e editar “Trocar variante” e o gatilho, oferecendo só variantes do conjunto. O Rust valida o mesmo.

### 7. Aceitação

- [x] Carrossel real: imagens e degradê visíveis; setas, pontos, arrastar e avanço de 4 s funcionam, inclusive do quinto para o primeiro, sem perder as imagens.
- [x] Todas as suítes, README e spec atualizados.
