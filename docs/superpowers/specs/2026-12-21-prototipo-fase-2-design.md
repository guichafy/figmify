# Protótipos interativos, fase 2: overlays, rolagem e componentes interativos

- **Data:** 21/12/2026
- **Situação:** etapas 4 (instâncias completas) e 5 (componentes interativos e gatilhos) implementadas, seguindo o [plano](../plans/2026-12-21-prototipo-componentes-interativos.md). As etapas 1 a 3 (arquivo de referência, overlays e rolagem) continuam como proposta.
- **Depende de:** fase 1, já implementada (ligações, reprodução, voltar, fluxos e transições simples).
- **Próxima fase:** [Smart Animate, variáveis e condições](2026-12-21-prototipo-fase-3-design.md).

As decisões marcadas com **(proposta)** são minhas e ainda não foram confirmadas por você.

## Intenção

A fase 1 permite percorrer telas inteiras. Um aplicativo real também abre menus e modais, rola conteúdo e muda o estado de botões, abas e seletores sem trocar de tela. A fase 2 cobre esses três comportamentos para que a pessoa valide um fluxo completo sem escrever código.

Exemplo no fluxo bancário: em **Transferências**, tocar em “Continuar” abre um modal de confirmação sobre a tela, a lista do **Extrato** rola com o cabeçalho fixo e o seletor “Pix / TED” alterna sozinho.

## Objetivos

1. **Overlays:** abrir, trocar e fechar uma tela sobre a atual, com posição, fundo e fechamento ao clicar fora.
2. **Rolagem:** áreas que rolam na vertical, na horizontal ou nas duas direções, camadas fixas e adesivas e a ação “Rolar até”.
3. **Componentes interativos:** uma instância troca de variante durante a reprodução, sem alterar o documento.
4. **Gatilhos:** ao passar o mouse, ao pressionar, ao arrastar e após um intervalo, porque os componentes interativos dependem deles.
5. Ler, editar, salvar e copiar esses dados no `.fig`, como a fase 1 faz com as ligações.

## Fora do escopo

- Smart Animate, variáveis e condições, que são a fase 3. Até lá, Smart Animate continua reproduzido como Dissolver.
- Teclado, voz e mídia como gatilhos. Continuam preservados no arquivo.
- Mapa visual com setas entre as telas no Canvas. É um item independente.
- Enviar a navegação para o agente, a IR ou o MCP. Veja [Decisões em aberto](#decisões-em-aberto).

## O que tornaria o resultado ruim

- A reprodução alterar o documento, sujar o histórico de desfazer ou marcar o arquivo como modificado.
- Uma ação que o Vibe Web ainda não entende ser perdida ao salvar, duplicar ou copiar.
- Uma instância deixar de seguir o componente principal no Figma porque a reprodução ou o painel gravou dados herdados nela.
- O Canvas de edição passar a rolar ou a receber cliques do protótipo.

## Restrições

- Leitura e gravação locais, sem a API do Figma e sem token.
- `switch_instance_variant` edita o documento e entra no histórico. A reprodução **não pode** usá-la.
- O renderizador DOM/SVG (`src/canvas/DomSvgRenderer.tsx`) também gera a referência da comparação visual em Code. Sem as propriedades novas, a saída dele precisa continuar idêntica.
- Textos em português, comentários e testes em inglês, e `invoke` apenas em `src/lib/tauri.ts`.

## Dados do Figma

Nomes conferidos no schema v101 incluído no projeto. A troca de variante e os gatilhos também foram conferidos em um arquivo real, descrito abaixo. **Overlays e rolagem ainda não foram observados em um arquivo.**

| Assunto | Campos |
| --- | --- |
| Ação de overlay | `connectionType: INTERNAL_NODE` com `navigationType: OVERLAY` ou `SWAP`; `connectionType: CLOSE`; `overlayRelativePosition` na ação |
| Overlay na tela de destino | `overlayPositionType` (`CENTER`, `TOP_LEFT`, `TOP_CENTER`, `TOP_RIGHT`, `BOTTOM_LEFT`, `BOTTOM_CENTER`, `BOTTOM_RIGHT`, `MANUAL`), `overlayBackgroundInteraction` (`NONE`, `CLOSE_ON_CLICK_OUTSIDE`), `overlayBackgroundAppearance` (`backgroundType`, `backgroundColor`) |
| Rolagem no frame | `scrollDirection` (`NONE`, `HORIZONTAL`, `VERTICAL`, `BOTH`), `scrollOffset` |
| Comportamento da camada | `scrollBehavior` (`SCROLLS`, `FIXED_WHEN_CHILD_OF_SCROLLING_FRAME`, `STICKY_SCROLLS`) |
| Ação de rolagem | `navigationType: SCROLL_TO`, `extraScrollOffset`, `transitionPreserveScroll`, `transitionResetScrollPosition` |
| Troca de variante | `navigationType: SWAP_STATE`, `transitionResetInteractiveComponents` |
| Gatilhos | `event.interactionType` (`ON_CLICK`, `ON_HOVER`, `ON_PRESS`, `MOUSE_ENTER`, `MOUSE_LEAVE`, `MOUSE_DOWN`, `MOUSE_UP`, `AFTER_TIMEOUT`), `event.transitionTimeout` |

### O que um arquivo real mostrou

Em 21/12/2026 a leitura foi conferida com um carrossel público da comunidade do Figma, de cinco slides, feito só com componentes interativos. O arquivo não está no repositório.

| Observação | Consequência |
| --- | --- |
| Durações e intervalos estão em segundos: `transitionDuration` 0,3 e `transitionTimeout` 4,0 | Confirma a conversão da fase 1 |
| Todas as trocas de variante usam Smart Animate | Na fase 2 o carrossel funciona com Dissolver. O movimento dos slides depende da fase 3 |
| Uma camada dentro da variante `Slide=1` troca para `Slide=2` | A troca vale para a instância que **contém** a camada, e não para a camada clicada |
| Os gatilhos usados são clique, passar o mouse, intervalo e **arrastar** | Arrastar entrou no escopo desta fase |
| Uma camada tem duas ligações de arrastar com destinos diferentes, sem campo de direção | O destino é a variante em que a camada arrastada mais se move na direção do gesto. A regra foi **deduzida** deste arquivo e ainda precisa ser comparada com o Figma |
| Há trocas sem destino e ações sem duração | Sem destino, não faz nada. Sem duração, usa 300 ms |
| Ligações próprias de uma instância ficam também na alteração da raiz do componente. As removidas ficam com `isDeleted` e as herdadas podem guardar só o campo alterado | Já tratado na fase 1 |
| Nenhuma camada usa os campos antigos de ligação | Reduz a prioridade de convertê-los |

**Campos antigos.** O `NodeChange` também tem uma forma anterior de guardar uma única ligação na própria camada: `transitionNodeID`, `transitionType`, `transitionDuration`, `easingType`, `interactionType`, `transitionTimeout` e `destinationIsOverlay`. O schema tem ainda `prototypeStartNodeID`. A fase 1 lê apenas `prototypeInteractions` e não interpreta esses campos.

A posição e o fundo do overlay ficam na **tela de destino**, e não na ligação. Mudar a posição afeta todas as ligações que abrem aquela tela, e o painel precisa dizer isso.

## Abordagens

### A. Estender o estado e o player da fase 1 (recomendada)

O estado de `src/lib/prototype.ts` ganha a pilha de overlays, a rolagem e a variante ativa de cada instância. O player aplica as variantes a uma cópia da árvore em memória e renderiza com o mesmo `DomSvgRenderer`.

- **A favor:** uma única renderização para editar, comparar e reproduzir. A lógica continua pura e testável no Node. O navegador resolve a rolagem, a inércia e as camadas adesivas.
- **Contra:** o renderizador precisa aceitar áreas roláveis, e trocar uma variante redesenha a tela inteira.

### B. Gerar uma página HTML e reproduzir em um iframe

- **A favor:** isola os eventos e abre caminho para compartilhar o protótipo.
- **Contra:** cria um segundo renderizador, que pode divergir do Canvas, além de um protocolo de mensagens. Compartilhar não faz parte do pedido.

### C. Reproduzir no Skia

- **A favor:** melhor desempenho em telas muito grandes.
- **Contra:** exige reimplementar rolagem, foco, leitor de tela e detecção de clique, que o DOM já oferece.

**Recomendo a A.** Ela aproveita tudo o que a fase 1 construiu, e B e C resolvem problemas que ainda não apareceram.

## Como funciona

### Estado da reprodução

```ts
interface Playback {
  current: string;
  history: { screenId: string; link: PrototypeLink }[];
  overlays: { screenId: string; link: PrototypeLink; anchor: Point | null }[];
  variants: Record<string, string>;                 // instância -> variante ativa
  scroll: Record<string, { x: number; y: number }>; // frame rolável -> posição
  motion: Motion | null;
  step: number;
}
```

Regras **(proposta)**:

| Ação | Efeito |
| --- | --- |
| Abrir overlay | Empilha a tela. Os cliques passam a valer só no overlay do topo |
| Trocar overlay | Substitui o overlay do topo. Sem overlay aberto, equivale a navegar |
| Fechar overlay | Remove o do topo. Sem overlay aberto, não faz nada |
| Navegar | Fecha todos os overlays e guarda a tela no histórico |
| Voltar | Com overlay aberto, fecha o do topo. Sem overlay, volta de tela |
| Clicar fora | Fecha o do topo somente com `CLOSE_ON_CLICK_OUTSIDE` |
| Rolar até | Rola o ancestral rolável mais próximo até a camada, somando `extraScrollOffset` |
| Trocar variante | Sobe pelos ancestrais até a instância cujo conjunto contém o destino e atualiza `variants` dela |
| Reiniciar | Volta ao estado inicial, inclusive rolagem e variantes |

**Esc** fecha a reprodução, como na fase 1. O overlay usa a própria ação de fechar ou o clique fora.

### Overlays

- O player desenha uma camada por overlay sobre a tela, na mesma escala dela.
- `MANUAL` usa `overlayRelativePosition` a partir da camada que disparou a ação. As demais posições usam os limites da tela.
- O foco do teclado entra no overlay ao abrir e volta à camada de origem ao fechar. As camadas de baixo ficam inertes.

- As transições de saída (`SLIDE_OUT_TO_*` e `MOVE_OUT_TO_*`), hoje reproduzidas como Dissolver, passam a ser suportadas aqui, porque são usadas principalmente ao fechar ou trocar overlays.

### Rolagem

- O leitor passa a expor `scrollDirection` e `scrollBehavior`. Só frames com direção diferente de `NONE` rolam.
- O `DomSvgRenderer` recebe uma propriedade opcional que ativa a rolagem. Sem ela, o Canvas e a comparação visual desenham como hoje.
- Camadas fixas são desenhadas fora da área que rola, preservando a ordem de empilhamento. Camadas adesivas usam `position: sticky`.
- `transitionPreserveScroll` e `transitionResetScrollPosition` definem se a posição é mantida ao trocar de tela. Sem os dois, a tela abre no topo.

### Componentes interativos

- Uma função pura recebe a tela, os conjuntos de variantes e o mapa `variants` e devolve a árvore a renderizar, sem tocar no original.
- Ao montar a variante, mantém posição, textos e demais alterações da instância. Reaproveita as regras de `switch_instance_variant` como referência, com os mesmos casos de teste nos dois lados.
- A variante só troca dentro do mesmo conjunto. Destino ausente ou de outro conjunto não faz nada e aparece como aviso no painel.
- Camadas dentro da instância herdam as ligações do componente, como já ocorre na fase 1.

**Pré-requisitos, já implementados:**

1. As instâncias de componentes avulsos também mostram suas camadas.
2. As instâncias dentro de instâncias são montadas em todos os níveis, com as alterações de caminho longo (`guidPath` com mais de um GUID), que guardam, por exemplo, a imagem de cada slide. As camadas montadas têm IDs virtuais, que nunca são gravados no `.fig`.
3. Uma instância duplicada continua sendo uma instância quando o componente está no arquivo. Na cópia para o Figma, as instâncias de todos os níveis levam seus componentes no canvas interno. Só viram frames quando o componente não está em nenhum arquivo aberto ou quando camadas foram adicionadas ou removidas. Falta colar no Figma um componente aninhado ou fora de um conjunto para confirmar que ele aceita a cópia.
4. Máscaras recortam as camadas acima delas no Canvas, na reprodução e na exportação. Só a transparência da máscara é considerada: os tipos contorno e luminância não têm tratamento próprio.

As linhas do subtítulo da tela **Preview** apareciam sobrepostas porque a altura de linha `RAW` é um múltiplo do tamanho da fonte e era lida em pixels. Agora ela acompanha o tamanho da fonte ao editar e continua gravada como múltiplo.

**Decisões da implementação:**

- A troca parte sempre da instância original do documento, e as alterações são associadas pelo nome das camadas do componente e pela ordem entre nomes repetidos.
- Passar o mouse e pressionar voltam à variante anterior ao terminar. As ações de tela com esses dois gatilhos não são reproduzidas nem oferecidas.
- As variantes ficam como estavam ao voltar a uma tela. `transitionResetInteractiveComponents` ainda não é lido.
- O intervalo mínimo é de 50 ms, para que variantes sem espera não travem o app. Sem valor no arquivo, usa 800 ms.
- Uma variante de tamanho diferente cresce conforme a restrição da instância: centro, lado oposto ou, nos demais casos, a partir do canto superior esquerdo. **(deduzido; comparar com o Figma)**
- O Auto Layout ao redor da instância não é recalculado durante a reprodução.

### Painel

- **Ação:** Ir para uma tela, Voltar, Abrir overlay, Trocar overlay, Fechar overlay, Rolar até e Trocar variante. As opções que não se aplicam à camada não aparecem.
- **Gatilho:** Ao clicar, Ao passar o mouse, Ao pressionar, Ao arrastar e Após um intervalo, este último em telas e variantes.
- **Overlay**, ao selecionar uma tela usada como destino: posição, fundo e “Fechar ao clicar fora”, com a lista das ligações afetadas.
- **Rolagem**, ao selecionar um frame: direção. Em uma camada dentro dele: Rola com a tela, Fixa ou Adesiva.

### Gravação e cópia

- `prototype.rs` continua guardando a interação original em `source` e altera apenas os campos editados.
- As ações novas passam a ser validadas: overlay exige uma tela, “Rolar até” exige uma camada da mesma tela e “Trocar variante” exige uma variante do mesmo conjunto.
- `keep_copied_destinations` já descarta ligações para camadas que não foram copiadas. A cópia precisa levar as telas usadas como overlay quando forem selecionadas em conjunto.

## Etapas

Cada etapa pode ser entregue separadamente.

1. **Arquivo real de referência.** Pendente. Componentes interativos já foram observados. Falta um `.fig` pequeno, sem dados privados, com navegação entre telas, overlay, rolagem e camada fixa. Se algum arquivo ainda usar os campos antigos, convertê-los em ligações na leitura, sem duplicar as que já estão em `prototypeInteractions`, e atualizar seus destinos ao duplicar e copiar.
2. **Overlays**, com fechar, posição e fundo. Pendente.
3. **Rolagem**, com camadas fixas e “Rolar até”. Pendente.
4. **Instâncias completas**, com os quatro pré-requisitos acima. Implementada.
5. **Componentes interativos** e os gatilhos de mouse, pressionar, arrastar e intervalo. Implementada.

## Testes

- **Node (`tests/prototype.test.mjs` e `tests/interactive.test.mjs`):** cada linha da tabela de regras, a montagem de variantes e a prova de que a árvore original não muda.
- **Rust (`figma/prototype/tests.rs`):** ler, editar, salvar, duplicar e copiar cada campo novo, preservando os que o painel não mostra.
- **Interface (`tests/studio/prototype.spec.mjs`, `interactive.spec.mjs` e `masks.spec.mjs`):** modal de confirmação, lista com cabeçalho fixo, seletor com duas variantes e um carrossel que avança por clique, por arrastar e sozinho, por mouse e teclado, verificando que nenhuma operação de edição foi enviada.
- **Regressão visual:** a comparação de Code e o Canvas continuam iguais em documentos sem protótipo.
- **Manual:** abrir no Figma um arquivo salvo pelo Vibe Web e reproduzir. Os testes automáticos não comprovam essa compatibilidade.

## Riscos

| Risco | Como reduzir |
| --- | --- |
| Valores reais do Figma diferentes do esperado | A etapa 1 vem antes de qualquer código |
| Camadas fixas mudarem a ordem de empilhamento | Teste visual com camada fixa entre duas que rolam |
| Lógica de variantes divergir entre Rust e TypeScript | Cada lado tem os próprios testes. Compartilhar os casos em JSON continua pendente |
| Tela com muitas camadas travar ao trocar variante | Medido: com 1.000 camadas, a troca leva até 5 ms, e com 5.000, até 55 ms. Não precisa de otimização por enquanto |

## Decisões em aberto

1. **O agente deve conhecer a navegação?** Hoje a IR e o MCP não incluem as ligações, então o código gerado não traz as rotas. Recomendo tratar isso em uma entrega própria, logo após a fase 1, porque não depende de overlays.
2. **Moldura de dispositivo.** O schema tem `prototypeDevice`. Recomendo deixar fora: não muda a validação do fluxo.

## Livre para quem implementar

Nomes internos, divisão em componentes, ícones e a forma de renderizar as camadas fixas, desde que as regras e os testes acima sejam atendidos.
