# Sidebar do Canvas: páginas separadas das camadas

**Design curto · 26/12/2026 · aprovado e implementado**

## Intenção

Na aba **Layers** é difícil saber quais páginas existem e onde se está. Os nomes das páginas são rótulos cinza no meio de uma árvore que abre toda expandida, em uma barra estreita e de largura fixa. A mudança deixa as páginas sempre à vista e mostra as camadas de uma página por vez.

## Abordagens

| Abordagem | Ganho | Custo |
| --- | --- | --- |
| **Lista de páginas separada das camadas (escolhida)** | As páginas continuam visíveis com qualquer quantidade de camadas | Muda mais a tela atual; uma página por vez |
| Páginas como sanfona na mesma árvore | Muda menos | Uma página grande aberta empurra as outras para longe |

## Estrutura

```text
 Chat  [Layers]  Assets        [+]
 ⌕ Filtrar camadas...
 PÁGINAS
 ▥ Biblioteca.ds.fig       DS  🗑
    Tokens & Styles             1
    Icons (Lucide)             32
  ▌ Components                 20
 ──────────────────────────────────
 CAMADAS DE COMPONENTS
              Recolher · Copiar 20
 › ❖ Button
 › ❖ Badge
```

## Comportamento

**Páginas**

- Agrupadas por arquivo. A linha do arquivo mantém o indicador de modificado, o selo (DS, Clip, Tela) e o botão de remover.
- Cada página mostra a quantidade de itens de nível superior. A página ativa é a do item que está no Canvas.
- Clicar em uma página mostra as camadas dela e abre o primeiro item no Canvas, como a troca de página no Figma. Se o item no Canvas já é dessa página, a seleção não muda.
- Em uma página vazia, a lista mostra "Esta página não tem camadas" e o Canvas não muda.
- A lista de páginas ocupa só o necessário, até 40% da altura, com rolagem própria.

**Camadas**

- Tudo começa recolhido. Uma página com um único item de nível superior abre o primeiro nível dele.
- A expansão é guardada por arquivo e camada, porque dois `.fig` podem repetir identificadores.
- Seleção feita no Canvas, pelo agente ou por desfazer/refazer ativa a página, expande os ancestrais e rola até a camada.
- **Recolher** fecha tudo na página ativa.
- **Copiar N** sai da linha da página e passa para o cabeçalho das camadas, com o mesmo rótulo acessível e a mesma condição (mais de um item, sem filtro).
- Cadeado e olho ficam fixos só quando o respectivo estado está ativo. Fora disso, aparecem ao passar o mouse ou focar.
- Arrastar para reorganizar continua como hoje.

**Filtro**

- Busca em todas as páginas e arquivos. Durante a busca, a lista de páginas some e os resultados aparecem agrupados por "arquivo · página", só com as páginas que têm resultado.

**Barra**

- As abas cabem em uma linha: sai o número de "Layers (N)" e **Novo** vira um botão só com ícone, com o mesmo rótulo acessível.
- **Layers** e **Assets** passam a ter largura ajustável de 240 a 480 px (padrão 280; na janela mínima de 1100 px o teto é 400, para sobrar Canvas), com o mesmo divisor do Chat, inclusive pelo teclado. A largura vale para a sessão, como a do Chat. O Chat mantém a própria largura.

## Fora do escopo

- Mostrar a página inteira no Canvas.
- Criar, renomear, reordenar ou excluir páginas.
- Mudar o conteúdo da aba Assets.
- Alterar o backend, o arquivo `.fig` ou criar chaves persistidas.

## Restrições e validação

- A interface continua em português e o chat permanece montado ao trocar de aba.
- A lógica de página ativa, caminho até a camada e filtro fica em funções puras em `src/lib/`, com testes no Node.
- Os testes do estúdio que esperam "Layers (0)" ou clicam em camadas internas precisam ser ajustados.
- Atualizar `docs/guia-de-uso.md` e `src/editor/AGENTS.md`.
- Validar com `pnpm build`, `pnpm test`, `pnpm test:studio` e `pnpm check:harness`.

## A critério da implementação

Divisão de `LayerTree.tsx` em componentes, nomes internos e detalhes visuais (espaçamento e cores do tema).
