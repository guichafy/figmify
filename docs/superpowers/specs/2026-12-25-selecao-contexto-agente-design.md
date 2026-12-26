# Seleção de contexto no chat do agente

**Arquitetura de informação e interação · 25/12/2026**

Implementada no [seletor](../../../src/agent/ContextPicker.tsx) e no [catálogo local](../../../src/agent/contextCatalog.ts) do chat de Canvas e Code.

## Decisão

Substituir o menu nativo ao lado de **Anexar** por um painel de busca ancorado no mesmo lugar. Quem sabe o nome digita imediatamente. Quem quer explorar encontra os componentes por categoria, com os ícones em um grupo próprio. A escolha continua sendo de um único item para o pedido ao agente.

O menu anterior do [painel do agente](../../../src/agent/AgentPanel.tsx) agrupava por arquivo e concatenava os filhos diretos de todas as páginas. Na [biblioteca padrão](../../../src-tauri/src/figma/shadcn_kit/mod.rs), isso colocava o quadro de estilos e os 32 ícones antes de **Button**. O nome da página também desaparecia. O seletor preserva os mesmos alvos e mostra a origem na busca.

## Exemplo com o quadro de estilos selecionado

Nesta situação, o painel abre acima do campo. A busca recebe o foco. O arquivo da seleção vem primeiro e **Ações** começa aberto. O rótulo **Atual** identifica o item em uso, mesmo quando o teclado aponta para outro resultado.

```text
┌──────────────────────────────────────────────┐
│ ⌕  Buscar em todos os arquivos…          Esc │
├──────────────────────────────────────────────┤
│ Biblioteca.ds.fig                            │
│ #  Shadcn Tokens & Styles              Atual │
│ ⌄  Ações                                  4  │
│     ◇ Button                    24 variantes │
│     ◇ Badge                      4 variantes │
│     ◇ Avatar                     3 variantes │
│     ◇ DropdownMenu               2 variantes │
│ ›  Formulários                            6  │
│ ›  Estrutura                              5  │
│ ›  Feedback                               5  │
│ ›  Ícones                                32  │
├──────────────────────────────────────────────┤
│ Telas.fig                                    │
│    Login                                     │
└──────────────────────────────────────────────┘
  Shadcn Tokens & Styles  ⌄      ◉     ☑ Anexar
```

**Login** ilustra um projeto com uma tela aberta. Os arquivos, nomes e totais vêm do projeto. Ao abrir **Formulários**, o grupo **Ações** se recolhe e aparecem Input, Textarea, Label, Checkbox, Switch e Select. Escolher **Checkbox** encerra a interação. Não há uma segunda etapa para escolher variante ou confirmar.

### Quando a pessoa digita `check`

```text
┌──────────────────────────────────────────────┐
│ ⌕  check                                  ×  │
├──────────────────────────────────────────────┤
│ 3 resultados                                 │
│  ✓  check                                    │
│     Biblioteca.ds.fig › Icons (Lucide)       │
│  ◇  Checkbox                     4 variantes │
│     Biblioteca.ds.fig › Components           │
│  ◉  check-circle-2                           │
│     Biblioteca.ds.fig › Icons (Lucide)       │
└──────────────────────────────────────────────┘
```

Na busca, o desenho à esquerda representa o item. O marcador **Atual** fica à direita, para que o próprio ícone `check` nunca pareça uma confirmação. O primeiro resultado recebe destaque de teclado. **Enter** escolhe o ícone exato. **↓** e **Enter** escolhem o componente. Digitar `but` e pressionar **Enter** escolhe **Button** na biblioteca padrão.

## Organização dos itens

| Conteúdo | Apresentação e regra de seleção |
| --- | --- |
| Seleção atual | Uma linha no início do arquivo ativo, inclusive para uma camada interna selecionada no Canvas. Na navegação, exibir essa linha apenas uma vez e contar nas categorias somente as opções restantes. Na busca, incluir o item na ordem dos resultados com o rótulo **Atual**. Se **Anexar** estiver desmarcado, o item continua atual. |
| Componentes da biblioteca | Seguir as categorias de [Assets](../../../src/lib/shadcnAssets.ts) na ordem Ações, Formulários, Estrutura, Feedback e Outros. Exibir somente grupos com itens. Cada conjunto ocupa uma linha e seleciona o próprio conjunto. A contagem de variantes é informativa. |
| Ícones | Grupo recolhido com o desenho vetorial local e o nome original por linha. Usar a identificação explícita do kit (`shadcn:icon/`). Um vetor dentro de um componente, por si só, não o torna um ícone. |
| Quadros e demais itens | Manter os filhos diretos das páginas, inclusive **Shadcn Tokens & Styles**, sob o nome original da página. Em arquivos de telas, preservar a ordem das páginas e dos itens. Uma página com um único item pode mostrar o nome da página na própria linha. |
| Outros arquivos | Mostrar todos os documentos abertos. Usar o papel do documento para reconhecer bibliotecas, mesmo renomeadas. Manter a ordem do projeto após o arquivo ativo. Sem seleção, começar pelo documento ativo ou pelo primeiro disponível. |

Abrir uma categoria recolhe a anterior no mesmo arquivo. O cabeçalho da categoria fica visível durante a troca. Se a seleção atual for um componente ou ícone e houver outros itens no grupo, abrir esse grupo por padrão. Nos demais casos, abrir a primeira categoria de componentes disponível. A ordem dentro de cada grupo segue o documento.

## Busca e interação

- **Busca global.** Consultar todos os grupos, inclusive recolhidos, e todos os arquivos. Comparar os termos com nome, categoria, página e arquivo, ignorando caixa e acentos. Tratar hífen, barra, sublinhado e espaço como separadores equivalentes. Assim, `chevron right` encontra `chevron-right`.
- **Ordenação.** Priorizar nome exato, depois início do nome, trecho do nome e, por último, correspondências que dependem do caminho ou categoria. Em empate, usar arquivo ativo, componentes antes de ícones na biblioteca e ordem original. Mostrar arquivo e página em cada resultado. Para homônimos na mesma página, acrescentar posição no Canvas e, se necessário, o identificador do nó.
- **Navegação.** A busca permanece visível e só a lista rola. As setas verticais percorrem as linhas. Enter ou clique alterna um grupo ou escolhe um item. Limpar a busca restaura os grupos e a rolagem anteriores. Esc ou clique fora fecha sem alterar a seleção, o rascunho ou **Anexar**. Ao fechar pelo teclado, devolver o foco ao seletor.
- **Confirmação.** Escolher um item atualiza o arquivo e o nó, marca **Anexar** e fecha o painel. A referência visual em Code continua no botão de olho. A pessoa pode desmarcar **Anexar** e revisar o contexto antes de enviar. Nenhuma escolha envia a mensagem ou insere uma instância.
- **Espaço e acessibilidade.** Aproveitar a largura do compositor. Abrir abaixo se houver mais espaço e limitar a altura à janela. Usar os temas do Figmify, foco visível, nomes acessíveis, estado expandido dos grupos e anúncio do total de resultados. Distinguir o destaque de navegação do rótulo **Atual** sem depender só de cor.

## Limites e responsabilidades

1. **Catálogo local.** Partir dos documentos abertos e da camada atual. A identidade é o par `docId` e `nodeId`. Enriquecer as linhas com metadados de conjuntos e ícones sem acrescentar variantes internas, duplicar a camada atual ou mesclar itens de arquivos diferentes. Recalcular o catálogo quando os documentos mudarem.
2. **Painel temporário.** Manter consulta, expansão, rolagem e foco apenas durante a interação. A navegação não muda o Canvas nem solicita a representação intermediária (IR). Em listas extensas, limitar a renderização à região visível e manter a linha em foco acessível.
3. **Seleção do agente.** Ao confirmar, validar se o alvo ainda existe e aproveitar o fluxo de seleção de [App](../../../src/App.tsx) e [AgentPanel](../../../src/agent/AgentPanel.tsx). Preservar o bloqueio durante uma execução e o isolamento dos chats de Canvas e Code. O seletor opera localmente com os dados do projeto aberto.

## Critérios de aceitação

| Cenário | Resultado esperado |
| --- | --- |
| Abrir com **Shadcn Tokens & Styles** selecionado | **Button** aparece sem rolar pelos ícones. Com o painel aberto, um clique o seleciona como conjunto de 24 variantes. |
| Procurar **Checkbox** sem digitar | Abrir **Formulários** e escolher **Checkbox** em dois cliques a partir do painel aberto. |
| Buscar `check` na biblioteca padrão | Distinguir o ícone exato, o conjunto **Checkbox** e o ícone **check-circle-2** pela forma e pela origem. |
| Buscar sem correspondência | Mostrar “Nenhum item encontrado” e **Limpar busca**. Enter não confirma o resultado anterior. |
| Mesmo nome em dois documentos | A origem é visível antes da escolha e o pedido usa o nó do arquivo escolhido. |
| Abrir com camada interna e **Anexar** desmarcado | Buscar, navegar e cancelar mantém a camada, o texto e a opção desmarcada. |
| Documento fechado ou execução iniciada durante a busca | Impedir confirmação desatualizada. Atualizar os resultados ou fechar o painel se a seleção ficar bloqueada. Não escolher outro item automaticamente. |
| Nenhum alvo disponível | Exibir “Abra um arquivo .fig ou selecione uma camada no Canvas”. Manter o chat disponível sem anexo. |
