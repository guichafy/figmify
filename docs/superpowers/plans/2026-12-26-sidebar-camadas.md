# Sidebar de camadas com lista de páginas — Plano de implementação

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** separar páginas e camadas na aba **Layers** e dar à sidebar largura ajustável.

**Architecture:** a lógica de página ativa, caminho até a camada e busca vira funções puras em `src/lib/layerTree.ts`. A aba Layers sai de `LayerTree.tsx` para `LayersPanel.tsx`; o estado de expansão continua em `LayerTree`, que fica montado ao trocar de aba. O divisor de largura do Chat vira um componente reutilizado.

**Tech Stack:** React 19, TypeScript, Tailwind v4, `node --test`, Playwright.

**Spec:** [2026-12-26-sidebar-camadas-design.md](../specs/2026-12-26-sidebar-camadas-design.md)

## Global Constraints

- Textos da interface em pt-BR; identificadores, comentários e nomes de testes em inglês.
- `Layers` e `Assets`: largura de 240 a 480 px, padrão 280, sem persistência.
- Sem mudanças no backend, no `.fig` ou em chaves `figmify.*`.
- Preservar os rótulos acessíveis: `Copiar página {página} de {arquivo} para o Figma`, `Remover documento {arquivo}`, `Novo arquivo .fig`.
- O chat permanece montado ao trocar de aba e depois das linhas de camadas no DOM.
- Sem commits: o repositório só permite commit quando pedido.

## Review Focus

- Dois arquivos com os mesmos identificadores de camada: expandir um não expande o outro (Task 1, Task 2).
- Página vazia e documento novo sem camadas: mensagem própria, Canvas inalterado (Task 2).
- Usuário recolhe o ancestral da camada selecionada: continua recolhido até a seleção mudar (Task 2).
- Seleção que não existe mais (documento removido, desfazer): a lista cai em uma página válida (Task 1).
- Busca sem resultado: mensagem em vez de área em branco (Task 2).

---

### Task 1: Funções puras da árvore

**Files:** Create `src/lib/layerTree.ts`, `tests/layerTree.test.mjs`.

**Interfaces — Produces:**

```ts
type Documents = readonly Pick<ParsedFigDocument, "id" | "pages">[];
export interface PageRef { docId: string; pageId: string }
export function layerKey(docId: string, nodeId: string): string;
export function nodeMatchesQuery(node: FigNode, query: string): boolean; // query já em minúsculas
export function findLayer(documents: Documents, docId: string | null, nodeId: string | null): (PageRef & { ancestorIds: string[] }) | null;
export function activePage(documents: Documents, docId: string | null, frameId: string | null): PageRef | null;
export function searchPages(documents: Documents, query: string): (PageRef & { frames: FigNode[] })[];
export function branchKeys(docId: string, nodes: readonly FigNode[]): string[];
```

- [x] Testes: `findLayer` devolve os ancestrais da raiz ao pai e respeita o documento quando os ids se repetem; `activePage` usa a página do item no Canvas, depois a primeira página com camadas do documento selecionado, depois a primeira página; `searchPages` omite páginas sem resultado; `branchKeys` lista só camadas com filhos.
- [x] `node --experimental-strip-types --test tests/layerTree.test.mjs` → falha por módulo ausente.
- [x] Implementar.
- [x] Mesmo comando → passa.

### Task 2: Aba Layers

**Files:** Create `src/editor/LayersPanel.tsx`, `tests/studio/layers.spec.mjs`; Modify `src/editor/LayerTree.tsx`.

**Interfaces — Consumes:** Task 1. **Produces:**

```ts
export function useLayerExpansion(documents, selectedDocId, selectedNodeId): LayerExpansion; // { expanded, setExpanded, revealKey }
export function LayersPanel(props): JSX.Element;
```

- [x] Testes no estúdio, com dois arquivos de ids repetidos e páginas múltiplas (uma vazia): páginas listadas com contagem e `aria-current`; clique em página troca as camadas e seleciona o primeiro item; página vazia; recolhido por padrão e página de item único aberta um nível; **Recolher**; expansão isolada por arquivo; revelação após seleção; busca agrupada e sem resultado; ícones de bloqueio e visibilidade.
- [x] `pnpm build && pnpm exec playwright test --config tests/studio/playwright.config.mjs layers` → falha.
- [x] Implementar conforme a seção **Comportamento** do design.
- [x] Mesmo comando → passa.

### Task 3: Barra e largura

**Files:** Create `src/editor/SidebarDivider.tsx`; Modify `src/editor/LayerTree.tsx`, `tests/studio/layers.spec.mjs`, `tests/studio/chat-history.spec.mjs`.

**Interfaces — Produces:** `SidebarDivider({ label, min, max, value, onChange(width: number | undefined) })`.

- [x] Testes: abas `["Chat", "Layers", "Assets"]` em uma linha; separador `Largura da sidebar do Canvas` muda a largura pelo teclado, restaura com Enter e não altera a do Chat.
- [x] Rodar → falha.
- [x] Implementar. O máximo segue a regra do Chat, `max(240, min(480, viewport - 700))`, para sobrar Canvas na janela mínima.
- [x] Rodar → passa.

### Task 4: Documentação e validação

**Files:** Modify `docs/guia-de-uso.md`, `src/editor/AGENTS.md`; ajustar specs que clicam em camadas internas.

- [x] Atualizar a descrição da sidebar e o passo de **Copiar**.
- [x] `pnpm build`, `pnpm test`, `pnpm test:studio`, `pnpm check:harness` → todos passam.
- [x] Conferir capturas do Playwright em 1100×700 e 1440×900, claro e escuro.
