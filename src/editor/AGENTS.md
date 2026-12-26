# src/editor — Viewport do Canvas, Inspetor e Árvore de Camadas

Interface interativa da área **Canvas & IR**: manipulação direta no Canvas infinito, árvore de camadas, propriedades de design, inspetor e seleção de imagens.

## Mapa do módulo

- [DesignChanges.tsx](DesignChanges.tsx) — comparação e atualização explícita do baseline de uma seleção.
- [CanvasViewport.tsx](CanvasViewport.tsx) — viewport 2D infinito, cursores (`V`, `H`/Espaço, `M`/Alt redlines, `Z`), réguas (`Shift+R`), overlay de cobertura DS (`Shift+O`), gestos de arraste/redimensionamento e despacho de `EditorOp`.
- [DesignEditorPanel.tsx](DesignEditorPanel.tsx) — aba **Design** (geometria, preenchimentos, imagens, variantes, propriedades nativas via `InstancePropsEditor`, Variable Modes multi-coleção, gatilho **Tema shadcn**, Auto Layout e desvincular instância).
- [InstancePropsEditor.tsx](InstancePropsEditor.tsx) — edição de propriedades `VARIANT`, `BOOLEAN`, `TEXT` e `INSTANCE_SWAP` (seletor pesquisável de ícones SVG) em instâncias de `ComponentSet`.
- [CanvasToolbar.tsx](CanvasToolbar.tsx) — navegação entre **Canvas**, **Protótipo** e **Tokens**, controle do inspetor e indicador de cobertura do DS.
- [CollectionModesMenu.tsx](CollectionModesMenu.tsx) — modos das coleções de variáveis na barra do Canvas. Com mais de uma coleção, ficam em um só menu para que **Exportar** e **Salvar .fig** continuem visíveis em 1100×700.
- [InspectorPanel.tsx](InspectorPanel.tsx) — inspetor direito recolhível com identidade da camada e propriedades de **Design** ou interações de **Protótipo**.
- [FrameChecks.tsx](FrameChecks.tsx) — aba Qualidade da auditoria com seleção de camada e alinhamento aos pixels via EditorOp.
- [FrameAuditDialog.tsx](FrameAuditDialog.tsx) — modal **IR & Audit** do frame, seleção de camadas com pendências e cópia de Markdown ou JSON.
- [MissingFontsDialog.tsx](MissingFontsDialog.tsx) — botão e lista das fontes do arquivo que faltam no computador. O comando `layout_canvas_text` informa as substituições a [../lib/fonts.ts](../lib/fonts.ts) e `set_missing_fonts` leva a lista à IR.
- [MissingImagesNotice.tsx](MissingImagesNotice.tsx) — aviso de imagens ausentes. Em uma colagem, conta o documento inteiro e pede o `.fig` de origem. Em um arquivo aberto, considera só as camadas visíveis da página atual, leva a elas e pode ser dispensado.
- [CodeConnectCard.tsx](CodeConnectCard.tsx) — cartão **Code Connect** da aba **Design**: componente vinculado à camada ou atalho para criar o vínculo.
- [LayerTree.tsx](LayerTree.tsx) — sidebar esquerda unificada de **Canvas & IR** com alternância **Chat** | **Layers** | **Assets** (largura ajustável), criação de `.fig`, busca/filtro, aba **Assets** com `ComponentSet`s reais da biblioteca `.ds.fig` por categoria (arraste e `+`) e atalho para anexar `Biblioteca.ds.fig` shadcn/ui.
- [LayersPanel.tsx](LayersPanel.tsx) — aba **Layers**: lista de páginas por arquivo (vazias recolhidas, remoção segura de documentos), árvore da página ativa, revelação da seleção e cópia de página inteira para o Figma. A lógica pura fica em [../lib/layerTree.ts](../lib/layerTree.ts).
- [SidebarDivider.tsx](SidebarDivider.tsx) — divisor de largura da sidebar (ponteiro e teclado).
- [ImagePicker.tsx](ImagePicker.tsx) — leitura e validação de arquivos de imagem importados para preenchimentos.
- [FigmaMiniPreview.tsx](FigmaMiniPreview.tsx) — busca e prévia reduzida de camadas Figma (compartilhada com `CodeConnectView`).
- [GridEditor.tsx](GridEditor.tsx) — edição de trilhas, espaçamento e ocupação das células de Grid.

## Invariantes críticos

- **Edições sempre via `EditorOp`:** o frontend nunca muta `ParsedFigDocument` localmente como fonte de verdade; toda edição despacha `EditorOp` via [../lib/tauri.ts](../lib/tauri.ts) e aplica o `WorkspaceSnapshot` retornado pelo Rust.
- **Mapeamentos ocultos por padrão:** o Canvas abre com o overlay de cobertura do Code Connect oculto até o usuário clicar no ícone de olho ou pressionar `Shift+O`. O indicador de cobertura abre **IR & Audit** sem alterar a sobreposição.
- **Proteção contra perda de dados (`LayersPanel.tsx` + `App.tsx`):** remover um documento ou reabrir o mesmo caminho deve sempre confirmar quando houver alterações não salvas (`unsavedDocuments`).
- **Instâncias vs camadas soltas:** respeite a semântica do Figma ao editar camadas dentro de `INSTANCE` (excluir oculta; reorganizar filhos exige **Desvincular instância**).
- **Cuidados de manutenção em `CanvasViewport.tsx`:** o componente tem alta densidade de estados e atalhos; ao adicionar gestos ou cálculos geométricos, extraia lógica pura para `src/lib/` com testes em `tests/` em vez de inflar handlers inline.

## Validação e skill

Ao alterar operações de edição ponta a ponta, consulte [`editor-op-change`](../../.agents/skills/editor-op-change/SKILL.md).

```bash
pnpm build
pnpm test
pnpm test:studio
```
