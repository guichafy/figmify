# Guia de uso e design

Referência detalhada dos fluxos de projetos, templates, Canvas & IR, protótipos navegáveis, integração offline com o Figma, Design Systems, Code Connect e Componentes.

## Abrir ou criar um projeto

O aplicativo desktop começa em **Projetos**. Use **Abrir projeto** e escolha uma pasta existente ou clique em um projeto recente. O Figmify carrega os arquivos `.fig` da raiz da pasta, identifica bibliotecas pelo sufixo `.ds.fig` e lê os perfis, vínculos e componentes do repositório. Se a pasta estiver vazia, crie um documento no Canvas ou use **Abrir .fig**.

Um repositório web sem arquivos `.fig` abre em **Code → Navegador**; os demais abrem no Canvas. Abrir um projeto não executa nem instala nada. Para ver o app, clique em [Rodar projeto](code-e-agente.md#rodar-projeto), na barra superior. Se a pasta não tiver um app que o Figmify consiga iniciar, o botão não aparece e o **Navegador** avisa.

Para **Criar projeto**, escolha uma das três opções, dê um nome ao projeto e indique onde criar a nova pasta.

- **Em branco** cria uma tela vazia para desktop, tablet ou celular.
- **Usar template** permite selecionar um Design System e conferir a prévia de Login, Painel ou Checkout. Os templates usam a cor da marca e os componentes disponíveis no perfil. Use **Gerenciar** para configurar um perfil. Para criar um template com um perfil específico de outro projeto, abra esse projeto antes de voltar a **Projetos**.
- **Importar do Figma** usa uma cópia local `.fig`. O arquivo original permanece intacto. Ao escolher o arquivo, a tela mostra a miniatura salva pelo Figma, o tamanho e o número de imagens, sem abrir as camadas. O nome sugerido não traz “(Community)” e pode ser editado. Durante a criação, a etapa em andamento aparece ao lado do botão.
  - **Se você só tem o link:** a página de um template na Figma Community não baixa o arquivo. Cole o endereço em **Link da Community** e clique em **Abrir**. Ele abre no seu navegador, e a tela mostra as quatro etapas até o `.fig`: **Open in Figma**, `⌘/`, **Save local copy** e a seleção do arquivo aqui. O Figmify só confere o formato do endereço; não acessa o Figma nem baixa o arquivo.
  - **Crédito:** com o link, informe também o autor e a licença que aparecem na página. O `README.md` do projeto recebe a seção **Origem do design**, com o texto de atribuição pronto. A CC BY 4.0, comum em templates gratuitos, exige que o crédito apareça no que você publicar.
  - **Primeiros passos:** com o projeto aberto, você pode levar [as páginas e as cores do arquivo](#começar-pelas-telas-do-design) para o app.

Com **shadcn/ui**, basta criar o projeto. Os componentes iniciais usam **Radix UI** por padrão. Para começar com **Base UI**, abra **Opções avançadas → Biblioteca inicial**. Essa opção também aparece ao criar um template pessoal. Cada biblioteca mostra os templates salvos com ela.

Clique em **Criar projeto** para abrir o Canvas. A nova pasta contém o design em `Telas.fig`, os arquivos de um [app React](#o-app-do-projeto), o perfil escolhido em `.figmify/design-systems.json` e, nos projetos em branco ou com modelos incluídos do shadcn/ui, a biblioteca `Biblioteca.ds.fig`. Use **Salvar .fig** para gravar as alterações do documento. Se já existir uma pasta com esse nome, o Figmify pede outro e não altera nada nela.

A lista de recentes guarda somente os caminhos neste computador. Remover um item da lista mantém a pasta no disco.

Na barra superior, **Projetos** permite trocar de projeto ou voltar ao editor. O botão com o ícone de repositório troca apenas a pasta de código e os perfis associados. **Abrir .fig** adiciona um arquivo ao espaço de trabalho atual e edita esse arquivo no próprio local.

O Figmify pede confirmação antes de descartar alterações não salvas: ao trocar de projeto, remover um documento, reabrir um arquivo ou fechar o aplicativo com a janela ou ⌘Q. Encerrar pelo Dock ou desligar o macOS fecha o app sem perguntar. Salvar um `.fig`, exportar uma imagem ou um PDF e exportar o `figmify.connect.json` substituem o arquivo somente depois que o conteúdo novo está inteiro no disco.

Para que um arquivo ou uma colagem pequena não esgote a memória, o Figmify recusa `.fig` cujo conteúdo passe de 1 GiB descompactado no ZIP, de 512 MiB no bloco de dados (16 MiB no de schema) ou de cerca de 2 GiB em memória depois de decodificado. Um `figmify.connect.json` que seja um link simbólico também é recusado.

### O app do projeto

Todo projeto criado já é um app que roda. Ele começa com uma página inicial simples, feita para ser substituída. As telas do `.fig` não viram código sozinhas: use **Implementar** para pedir isso ao agente. Em um design importado, o app também pode [começar com uma página por tela](#começar-pelas-telas-do-design).

- **Instalação:** depois de criar, o Figmify baixa as bibliotecas do app em segundo plano, uma única vez. Isso usa a internet, e você pode editar o Canvas enquanto espera. Se faltar o Node.js ou a internet, o projeto continua criado, e a barra superior mostra **Tentar novamente**. Reabrir o projeto não instala nada: se faltar algo, a instalação acontece em **Rodar projeto**.
- **Biblioteca nova com o app rodando:** ela só aparece depois de **Reiniciar**, no menu ao lado de **Ver app**, que pergunta antes de atualizar o projeto.
- **Programas necessários:** Node.js 22.12 ou mais recente e, para ver o app dentro do Figmify, o Google Chrome. O Figmify avisa o que falta, mas não instala esses programas.
- **Componentes:** todos os apps usam Tailwind CSS. Com **shadcn/ui**, em qualquer uma das duas bases, o app já traz os mesmos 20 componentes do Canvas e o `components.json`. Um perfil seu de arquitetura `shadcn-registry` segue a mesma regra: Base UI quando é a base dele, Radix nos demais casos. Com React Aria, o app começa sem componentes, e **Inicializar** os configura. Com outro perfil personalizado, o app recebe as cores e medidas, mas os componentes que o perfil cita precisam ser criados ou instalados.
- **Claro ou escuro:** nos apps com shadcn/ui, a página acompanha a cor de fundo do perfil e fica escura quando ele não tem uma. Nos demais, a página é clara. A tela em branco do Canvas começa escura em todos os perfis e não muda o app.
- **Dados de exemplo:** enquanto você desenvolve, o app recebe respostas fictícias no lugar da API. Uma chamada sem resposta definida falha e aparece no console do navegador. O `README.md` do projeto mostra onde ficam as respostas e como usar uma API de verdade. A versão de produção não inclui os exemplos. WebSocket, EventSource e chamadas síncronas não recebem respostas de exemplo e vão à rede.
- **Sem o Figmify:** em outro computador, bastam `npm install` e `npm run dev`. O `AGENTS.md` do projeto mostra a agentes e devs onde fica cada coisa, e o `CLAUDE.md` leva essas instruções ao Claude Code.

#### Começar pelas telas do design

Depois de importar um `.fig`, o Figmify mostra as telas e as cores que encontrou. Você escolhe o que levar para o app:

- **Páginas:** cada tela marcada vira um arquivo em `src/pages/` e um endereço, como `#/sign-in`, em `src/routes.ts`. O app abre com a lista de páginas, e cada uma mostra o nome da tela e o aviso de que falta implementar. O nome da tela pode coincidir com um tipo do React, como `Component Type`. A geração das rotas dispensa o agente. Telas são os quadros com tamanho de dispositivo, com a mesma regra de [**Tokens → Em uso**](#exportar-tokens-em-css-e-tailwind).
- **Cores:** nos apps com shadcn/ui, a prévia mostra o resultado antes de gravar. O fundo vem da cor mais comum entre as telas e decide se o app é claro ou escuro. As demais cores vêm dos vínculos sugeridos pelos nomes, os mesmos de **Tokens**. O que o design não define recebe a cor padrão do app para aquele fundo, e um texto sem contraste é ajustado. As cores também passam para o Design System do projeto, e as próximas exportações as mantêm.
- **Implementação:** o agente recebe um pedido por página, com o design da tela, e começa a próxima quando a anterior termina. O chat de **Code** mostra o progresso, como em `Implementando 2 de 7 · Tables`. **Parar** interrompe o pedido atual. Se o agente ainda estiver conectando, a tela fica sem envio. **Continuar** retoma a mesma tela. Se o agente informar que a instalação ainda está em andamento, a fila aguarda três segundos antes de tentar de novo. Outras falhas interrompem a sequência. Fechar o projeto encerra a sequência.

**Pular** deixa o projeto como foi criado. O Figmify pergunta uma única vez, e só altera arquivos que ainda estão como ele os criou.

**Ver detalhes**, abaixo de **Criar projeto**, lista as tecnologias e as pastas principais antes da criação.

### Componentes entre arquivos abertos

Editar um componente atualiza suas instâncias no mesmo arquivo e nos outros arquivos abertos, como as telas que usam uma biblioteca `.ds.fig`. Os valores que a instância já tinha alterado são mantidos. O arquivo cuja instância mudou fica marcado como não salvo: salve-o para gravar a mudança. **Desfazer** no arquivo do componente reverte também as instâncias; **Desfazer** em uma tela não reverte o que veio da biblioteca. Uma instância cujos valores já eram diferentes dos do componente, por exemplo porque a biblioteca mudou em outra sessão, é tratada como ajustada e não é sobrescrita.

## Criar e usar seus templates

Em **Projetos → Meus templates**, clique em **Criar template**. Você também pode começar em **Usar template → Criar template**. Dê um nome e escolha um Design System configurado. Cada perfil tem sua própria lista de templates. Perfis salvos com um template continuam disponíveis no criador mesmo depois de trocar de projeto.

- **Agente de código** · Descreva a tela e clique em **Gerar prévia**. O agente configurado recebe o pedido e o contexto do Design System em uma sessão separada, com um Canvas temporário. Revise as permissões solicitadas. Para experimentar sem credenciais, ative **Usar simulador local** em **Configurar agente**. Mantenha o servidor MCP habilitado.
- **Arquivo Figma** · Selecione uma cópia local `.fig`. A prévia mostra a primeira camada visível. O template inclui todas as páginas do arquivo e mantém o visual original. Vincular o perfil não converte automaticamente cores ou componentes.

Revise a prévia e clique em **Salvar template**. O template fica selecionado para criar um projeto imediatamente. Você também pode voltar a **Projetos** e escolher o item em **Meus templates** mais tarde. Em **Usar template**, a lista mostra apenas as opções do Design System escolhido.

O Figmify salva uma cópia do arquivo e a configuração do Design System neste computador. Alterações posteriores no perfil ou no arquivo original não afetam essa cópia. Cada projeto recebe uma cópia independente. A lixeira em **Meus templates** exclui somente o item da biblioteca local.

## Aparência

O Figmify abre em modo claro no primeiro uso. Use o sol ou a lua na barra superior para trocar de tema. A preferência fica salva neste computador. Os arquivos `.fig` mantêm suas próprias cores. Para alterar o tema de um frame, use **Mode** no Canvas.

## Canvas, inspetor e tokens

- **Parser offline `.fig` & clipboard Kiwi (`src-tauri/src/figma/`):** decodificador dinâmico em Rust puro para o schema binário **Kiwi** (varint, ZigZag, float32 rotacionado de Evan Wallace, structs, messages, enums) com descompressão automática **Zstd / raw DEFLATE / Zlib**. Suporta múltiplos `.fig` simultâneos no mesmo workspace (ex.: `DesignSystem.fig` + `Screens.fig`) com resolução cruzada local de instâncias por `componentKey` e nome canônico.
- **Canvas infinito 2D (`src/editor/CanvasViewport.tsx`, `InspectorPanel.tsx`, `LayerTree.tsx`):** cursores dedicados (`V` Select, `H`/Espaço Hand Pan, `M`/Alt Redlines de distância em `#FF3366`, `Z` Zoom no cursor), réguas de pixels (`Shift+R`), alças de seleção nítidas, breadcrumb clicável e sincronia bidirecional de hover com a árvore de camadas.
- **Sobreposição de mapeamentos:** o Canvas abre com os mapeamentos ocultos. Para exibir os vínculos do Code Connect sobre o design, use o ícone de olho ou pressione `Shift+O`.
- **Painéis do Canvas** · Em **Canvas & IR**, a barra superior alterna entre **Canvas**, **Protótipo** e **Tokens**. Canvas e Protótipo compartilham a seleção e o painel esquerdo com **Chat**, **Layers** e **Assets**. Ajuste a largura pela borda direita, inclusive pelo teclado. No canto superior direito, clique em **Design** ou **Interações** para recolher ou reabrir o inspetor. Cada aba lembra sua escolha enquanto o projeto estiver aberto.
- **IR & Audit** · Clique no percentual de cobertura do DS na barra superior de Canvas ou Protótipo. A auditoria mostra quantas instâncias do frame têm vínculo no Code Connect e quais cores estão sem token, com sugestões quando disponíveis. Clique em um item para abrir a camada em **Design**. Em **Markdown** e **JSON**, use **Copiar IR** para copiar a representação do frame no formato exibido. Feche a janela com `Esc`.
- **Design** edita a camada, exibe propriedades nativas de componentes (`VARIANT`, `BOOLEAN`, `TEXT` e `INSTANCE_SWAP` com seletor de ícones SVG), seletores simultâneos por coleção de variáveis (ex.: `Theme` e `Style`), também reunidos no menu **Modos** da barra do Canvas e, em instâncias e componentes, o cartão **Code Connect**: o componente React vinculado, com prévia, ou **+ Mapear no Code Connect**.
- **Tela inicial:** um projeto reabre na última tela vista. Na primeira vez, o Canvas procura uma tela com tamanho de dispositivo e componentes, e deixa de lado capa, licença e introdução do arquivo.
- **Páginas e camadas (aba Layers):** **Páginas** lista as páginas de cada arquivo com a quantidade de itens de nível superior e destaca a do item que está no Canvas. Páginas vazias, que muitos arquivos usam como separadores, ficam recolhidas em **Mostrar N páginas vazias**. Clicar em uma página mostra as camadas dela em **Camadas de …** e abre o primeiro item no Canvas. As camadas começam recolhidas (uma página com um único item já abre o primeiro nível), e uma seleção feita no Canvas, pelo agente ou por desfazer/refazer expande o caminho até ela. O botão de recolher fecha todas as camadas da página. O filtro busca em todos os arquivos e agrupa os resultados por página.
- **Componentes de mesmo nome (aba Assets):** quando dois componentes têm o mesmo nome, a lista mostra a página ou a biblioteca de cada um. A busca também aceita a página, como em `button components`. Os mais usados nas telas vêm primeiro, e o ícone de alvo mostra o componente no Canvas quando ele está em uma página do arquivo.
- O Figmify gera a **biblioteca nativa shadcn/ui** offline ao criar um projeto em branco ou com um modelo incluído em Radix UI ou Base UI. O arquivo `Biblioteca.ds.fig` reúne duas coleções de variáveis (`Theme` Light/Dark com 32 tokens semânticos e `Style` com os 8 estilos `Vega`, `Nova`, `Maia`, `Lyra`, `Mira`, `Luma`, `Sera` e `Rhea`), 32 ícones vetoriais Lucide e 20 `ComponentSet`s reais ligados aos 20 componentes React de `src/components/ui/`. Na aba **Assets**, arraste qualquer componente real ou clique em `+` para instanciar. Projetos antigos podem anexar a biblioteca pelo botão **Adicionar biblioteca shadcn/ui**.
- Abra **Tema shadcn** no Canvas, no Inspetor ou em Tokens. Em **Temas prontos**, escolha uma combinação e compare **Atual** e **Proposta** em **Claro** e **Escuro**. Em **Avançado**, ajuste o tema ou importe um preset do shadcn/ui Create ou CSS do tweakcn. Em **Meus temas**, guarde uma cópia da proposta. Confira o resumo no rodapé e escolha **Revisar alterações** quando a opção aparecer. **Aplicar tema** altera o desenho em memória. Salve os arquivos modificados no Canvas. A [sincronização com o código](temas-e-formulas.md#sincronizar-com-o-código-do-projeto) é opcional e começa desmarcada.
- **Contraste do tema:** na prévia da proposta, clique em **Ver pares** ou **Conferir** para abrir **Avançado → Acessibilidade**. Confira o elemento e o modo com contraste baixo. Você pode experimentar o texto sugerido e **Desfazer** antes de aplicar, ou editar as cores se não houver sugestão. As cores importadas só mudam por escolha sua. [Veja quais pares são avaliados](temas-e-formulas.md#conferir-o-contraste).
- **Design Tokens (W3C DTCG), edição ao vivo no `.fig` e agente ACP (`src-tauri/src/figma/tokens.rs`, `src-tauri/src/design_systems/tokens_scanner.rs`):** extrai tokens em 3 níveis — **Variables** (com resolução de `VARIABLE_ALIAS` e múltiplos modos `Light`/`Dark`), **Styles locais** (`FILL` e `TEXT`) e **fallback de valores observados nas camadas** (inclusive em colagens `⌘V`). Em **Canvas & IR → Tokens**, é possível editar valores de variáveis do `.fig` por modo (`COLOR`, `FLOAT`, `STRING` e `BOOLEAN`) com **Desfazer / Refazer** direto, propagação automática entre `.ds.fig` e telas abertas, aviso ao converter aliases e indicador explícito para exportar ou atualizar o repositório. A detecção local lê os arquivos reais de estilo/tema do repositório (`components.json`, `:root`/`@theme`/`.dark`, JSON DTCG) e o painel lateral sob demanda abre o chat de **Canvas & IR** para **Sugerir** (somente leitura no repositório, com proposta revisável para salvar em `.figmify/design-systems.json`). **Configurar no código** leva o pedido ao chat de **Code**, que atualiza os arquivos reais do projeto sob as permissões ACP. Os vínculos alimentam o MCP, a IR, a exportação (**shadcn / tweakcn `@theme inline`**, **Tailwind v4 `@theme`**, **CSS Custom Properties** e **W3C DTCG JSON**) e o detector de drift.

<details>
<summary>Ver o mesmo frame em Canvas, Protótipo e IR & Audit</summary>

| Design aberto | Design recolhido |
| --- | --- |
| ![Canvas com as propriedades da camada à direita](assets/canvas-ir.png) | ![Canvas ampliado ao recolher o inspetor](assets/canvas-ampliado.png) |

| Protótipo | IR & Audit |
| --- | --- |
| ![Fluxo e ligações no painel de Interações](assets/canvas-prototipo.png) | ![Cobertura do frame, instâncias sem vínculo e cores sem token](assets/canvas-auditoria.png) |

</details>

### Exportar tokens em CSS e Tailwind

**Tokens** começa em **Em uso**, com o que as telas do arquivo mostram; **Todos** tem a lista completa. Telas são os quadros com tamanho de celular, tablet ou desktop fora das páginas de capa, licença e documentação, como `Colors` ou `Components`. Se houver uma página chamada `Pages`, `Screens`, `Telas` ou parecida, só ela conta.

A exportação leva os tokens em uso, os vinculados e os do Design System. Marque **Incluir os tokens que nenhuma tela usa** para levar todos, como a paleta inteira de um template. Em um arquivo sem telas, todos são exportados.

Quando os nomes do design correspondem aos do shadcn/ui, como `Surface/surface-default` e `--background`, **Vínculos sugeridos** permite revisar e aceitar todos de uma vez. O valor vinculado substitui o do perfil na exportação. Se o arquivo tiver um só modo, os valores vão para a página clara ou escura, conforme a cor ligada a `--background`.

A exportação inclui todos os modos do arquivo. Com **Modo único**, os valores dos outros modos ficam em `[data-theme="…"]`, com um aviso, e só valem onde esse atributo existir. A detecção só troca a estratégia de modos salva quando encontra outra no código: um bloco `.dark`, `[data-theme]` ou `prefers-color-scheme` que define tokens. Os arquivos exportados pelo Figmify não contam.

Nem tudo o que está no Figma pode entrar em um arquivo CSS:

- **Textos e nomes:** um texto que não é um valor de CSS, como `Compre agora!`, é gravado entre aspas. Um token cujo nome não é válido em CSS fica fora do arquivo.
- **Imagens:** em `url()`, só continuam como endereço os que começam com `http://`, `https://`, `//`, `data:` ou `#`. Um caminho local, como `/logo.png`, vira texto, e a imagem precisa ser indicada no código. O motivo é a segurança: ao gerar a versão de produção, o Vite inclui nela os arquivos locais que encontra, e um `.fig` de outra pessoa poderia apontar para um arquivo do seu computador.
- **Larguras no Tailwind:** um `--breakpoint-*` ou `--container-*` só entra no tema quando é uma medida simples, como `640px`. Os outros valores ficam em `:root`, e a classe correspondente, como `max-w-page`, não é criada.
- **Nomes do próprio Tailwind:** no formato Tailwind, um token com o nome de uma variável do Tailwind muda as classes do app. Com `--spacing` de 16 px, por exemplo, `px-6` passa de 24 para 96 px. Um **Prefixo CSS** em **Tokens**, como `--marca-`, evita a coincidência.

Em um projeto criado pelo Figmify, o destino padrão é `src/styles/theme.css`, e a exportação substitui o arquivo inteiro. Por isso, ela acrescenta no fim o que o app precisa:

- **Cores:** a página continua clara ou escura como já era. As cores que ficariam ilegíveis são ajustadas e aparecem listadas em um comentário.
- **Marca:** para trocar a cor da marca, vincule um token de cor a `--brand` ou edite `--brand` nesse arquivo. A exportação mantém o valor. Se ele puder quebrar o arquivo ou usar uma variável que deixou de existir, a marca do projeto volta e o valor aparece no comentário.
- **App alterado para alternar entre claro e escuro:** só a marca é acrescentada, e uma marca vinculada usa o valor claro em todos os modos. As variáveis que não estão na exportação ficam com os valores dos estilos do app. Confira o contraste em cada modo.

## Protótipos navegáveis

A aba **Canvas & IR → Protótipo** liga as telas de uma mesma página do arquivo `.fig`, como no Figma, e simula a navegação sem gerar código.

1. Crie as telas com **Nova tela** ou **Duplicar tela**, ou abra um arquivo que já tenha várias.
2. Selecione uma camada, como um botão, e clique em **Adicionar ligação**. Escolha o gatilho, a ação (**Ir para uma tela**, **Voltar** ou **Trocar variante**), o destino e a transição: instantânea, dissolver, entrar, empurrar ou deslizar, com duração e ritmo.
3. Selecione a tela inicial e clique em **Iniciar fluxo aqui**. Um arquivo pode ter vários fluxos, cada um com seu nome.
4. Clique em **Reproduzir**. A reprodução começa no fluxo da tela selecionada, no primeiro fluxo do arquivo ou, sem fluxos, na tela selecionada. Clicar fora de uma ligação destaca as áreas clicáveis. **Tab** e **Enter** também funcionam, e **Esc** fecha.

A reprodução não altera o documento. A opção de movimento reduzido do sistema desativa as transições.

As ligações são lidas e gravadas no `.fig` nos campos de protótipo do Figma. Instâncias herdam as ligações do componente até receberem uma própria. Ao remover todas as ligações próprias, voltam a seguir o componente. Se uma tela de destino for excluída, a aba mostra um aviso para escolher outra.

Ao duplicar uma tela, a cópia mantém as ligações, mas não o início de fluxo. **Copiar p/ Figma** mantém as ligações entre as telas copiadas juntas e remove as que apontam para telas fora da seleção. Use **Copiar** ao lado do nome da página para levar o fluxo inteiro.

**Trocar variante** muda, durante a reprodução, a instância que contém a camada, sem alterar o documento. Textos, imagens, cores e tamanho próprios da instância continuam na nova variante, associados pelo nome das camadas do componente. A ação só aceita variantes do mesmo conjunto. As variantes continuam como estavam ao voltar a uma tela, e **Reiniciar** desfaz todas.

| Gatilho | Comportamento na reprodução |
| --- | --- |
| Ao clicar | Também responde a **Tab** e **Enter** |
| Ao arrastar | Começa após 8 px. Com mais de um destino, escolhe a variante em que a camada arrastada mais se move na direção do gesto |
| Ao passar o mouse e Ao pressionar | Só trocam variantes, e a variante anterior volta quando o gesto termina |
| Após um intervalo | Disponível em telas e variantes. O intervalo é cancelado ao trocar de variante, sair da tela, reiniciar ou fechar |

Os gatilhos de entrar e sair com o mouse, apertar e soltar o botão, criados no Figma, também são reproduzidos. A troca de variante não recalcula o Auto Layout ao redor: se a nova variante for maior, ela cresce a partir do canto superior esquerdo, do centro ou do lado oposto, conforme a restrição da instância.

Overlays, rolagem, variáveis, condições e gatilhos de teclado criados no Figma ficam preservados ao salvar e aparecem na aba, mas ainda não são reproduzidos. Smart Animate e as demais transições sem suporte são reproduzidas como dissolver. As próximas etapas estão nas especificações da [fase 2](superpowers/specs/2026-12-21-prototipo-fase-2-design.md) e da [fase 3](superpowers/specs/2026-12-21-prototipo-fase-3-design.md).

## Copiar e colar entre o Figma e o Figmify no macOS

No Figma, selecione um frame ou uma camada e pressione **⌘C**. No Figmify, clique no Canvas e pressione **⌘V** (usando o formato `<!--(figma)...(/figma)-->`), ou use **Colar do Figma** para escolher o nome da seleção. O Figmify cria um documento separado. Se estiver editando um texto, pressione **Esc** antes de copiar a camada.

Para enviar de volta, selecione a camada no Canvas do Figmify e use **⌘C** ou **Copiar p/ Figma**. Cole com **⌘V** no canvas do Figma. Para conferir o resultado, expanda o frame em **Layers** e selecione um texto para editar.

Para levar vários frames juntos, limpe o filtro de camadas e abra a página em **Layers** e clique em **Copiar** ao lado de **Camadas de …**. O número indica quantos itens de nível superior serão copiados. Cole uma vez no Figma para manter a distância e o alinhamento entre os frames.

### Colar usando apenas o arquivo de origem

1. Salve uma cópia local do projeto no Figma. No Figmify, abra **Colar do Figma**, clique em **Usar somente um .fig** e escolha a cópia.
2. Cole na janela de importação ou feche a janela e use **⌘V** no Canvas. A faixa superior mostra qual arquivo está ativo. Esse modo usa o conteúdo da seleção e procura as imagens ausentes exclusivamente no arquivo indicado, sem recorrer ao cache, a arquivos avulsos ou a outros documentos abertos.
3. Se faltarem imagens no arquivo escolhido, a importação é interrompida antes de criar o documento. Troque a origem e repita a colagem. Salve o documento importado para incorporar as imagens ao novo `.fig`.

A escolha vale para as próximas colagens nesta sessão até clicar em **Voltar ao automático**, trocar de projeto ou reiniciar o Figmify. A abertura normal de arquivos continua com a busca automática.

### Busca automática

A integração com o Figma usa os dados da seleção e os arquivos `.fig` locais. O Figmify não consulta a API do Figma, não requer token e não lê nem grava cache de imagens. Quando a origem exclusiva está desativada, a busca automática lê diretamente os arquivos `.fig` abertos e confere cada imagem pelo conteúdo. Uma seleção anterior, uma alteração em memória ou um PNG avulso na mesma pasta não servem de fonte.

Ao abrir um `.fig`, o aviso aparece só na página que usa uma imagem que o arquivo não tem. **Mostrar camadas** leva a cada uma, para você escolher outra imagem em **Design**, e o **x** dispensa o aviso naquele arquivo.

Se o aviso de imagens ausentes continuar em uma colagem, salve uma cópia local no Figma e clique em **Usar .fig de origem** no Figmify. Escolha o `.fig` que contém as imagens. O Figmify pode ler as imagens de variantes sem abrir outro documento nem alterar o original. Salve o documento recuperado para incorporar as imagens ao `.fig`. Uma referência sozinha não contém os pixels da imagem.

### Imagens, máscaras, instâncias e fontes

Para substituir um preenchimento, selecione a camada no painel **Design** e use **Usar imagem** ou **Trocar imagem**. Escolha **Preencher** para cobrir a área ou **Ajustar** para mostrar a imagem inteira. As alterações aceitam desfazer e refazer.

Máscaras do Figma recortam as camadas acima delas no Canvas, na reprodução de protótipos e na exportação. O recorte usa a transparência da máscara. Máscaras de contorno ou de luminância podem aparecer diferentes do Figma.

Se o arquivo usa fontes que o computador não tem, a barra do **Canvas** mostra quantas são. Clique no aviso para ver cada fonte, quantos textos ela afeta e um dos textos no Canvas. O aviso mostra a família que o Canvas usa no lugar, sem mudar o arquivo. Veja [Fontes locais e quebras de linha](fontes-locais.md). O agente recebe a mesma lista na IR e pode sugerir pacotes de fontes abertas para o app, mas só instala com a sua autorização.

Ao copiar uma instância com seu componente disponível no Figmify, ele acompanha a seleção no canvas interno do Figma, com o conjunto de variantes, se houver. O mesmo vale para as instâncias que estão dentro dela e para os componentes que elas usam, com imagens, vetores, máscaras e restrições. Os componentes podem estar em outro arquivo aberto. Use os seletores de variante no painel **Design**. O conjunto também volta com a instância para o Figmify. Isso mantém as opções locais sem publicar uma biblioteca na conta do Figma. O Figma pode oferecer **Restore Component** para colocar o mestre no canvas. Quando o componente está ausente ou a estrutura dos filhos diverge do mestre, o Figmify conserva as camadas como frames editáveis com a referência de origem. Se você usar **Create component** no Figma, o novo componente mestre tem prioridade sobre a referência anterior.

As camadas de uma instância lida do `.fig` seguem o componente. Aparência, textos e visibilidade podem mudar em cada instância e são gravados como alterações dela. Excluir uma dessas camadas a oculta. Para adicionar, agrupar, duplicar ou mover camadas para dentro ou para fora dela, use **Desvincular instância** no painel **Design**. A posição e a rotação de uma camada interna são preservadas no Figmify, mas o Figma pode recalculá-las a partir do componente.

Camadas duplicadas ou desvinculadas podem perder detalhes que o Figmify ainda não representa, como traço pontilhado e alinhamento do traço. As camadas originais mantêm esses detalhes ao salvar. Um preenchimento de uma camada espelhada intacta também conserva o modo de mesclagem ao editar outra camada. Ao editar um preenchimento vinculado a um estilo de cor compartilhado, confira o resultado no Figma. Salvar o arquivo mantém o vínculo com esse estilo.

O Figmify mantém os textos editáveis e reaproveita os glifos originais quando o texto e suas métricas são preservados. Quando precisa recalculá-los, procura a família instalada, depois uma equivalente local e por fim a Inter incluída no aplicativo sob a [licença SIL Open Font License](../src-tauri/fonts/Inter-LICENSE.txt). Uma fonte substituída pode mudar a largura das palavras. O recálculo ainda pode deixar de reproduzir o alinhamento vertical, a transformação em maiúsculas ou minúsculas e a decoração do texto original.

## Design Systems, Code Connect e Componentes

### Multi-Design System em 3 camadas

O gerenciador (`src-tauri/src/design_systems/`) separa:

1. **Design System (Marca/Visual)**
2. **Arquitetura/Spec:** `proprietary-ds`, `shadcn-registry`, `npm-package`, `local-custom`
3. **Primitivos Headless:** `proprietary`, `radix-ui`, `base-ui`, `react-aria`, `native`

**shadcn/ui** aparece uma única vez. Abra **Criar / Gerenciar Design Systems → shadcn/ui → Bibliotecas detectadas** para ver Radix UI, Base UI e React Aria quando presentes. A lista mostra quantos arquivos importam ou reexportam cada biblioteca, quais pacotes estão declarados no `package.json` da raiz e qual base está configurada no `components.json`. Uma dependência declarada pode ainda não ter sido usada no código.

O Figmify detecta as bibliotecas ao abrir o repositório e acompanha alterações externas enquanto ele estiver conectado, mesmo com a prévia fechada. Ao salvar, renomear ou excluir arquivos de código, `package.json` ou `components.json`, o catálogo, as bibliotecas e os registries se atualizam automaticamente. Salvamentos em sequência são agrupados. A atualização preserva o perfil ativo, os rascunhos e o Canvas. Se o sistema não permitir o monitoramento, o Figmify verifica os arquivos a cada 15 segundos.

O Figmify analisa imports e reexportações estáticas em até 250 arquivos TSX e mais 250 arquivos TS, JS ou JSX, com até 1 MiB por arquivo e até oito níveis de diretórios. Um componente que usa outra biblioteca por meio de um intermediário pode não ter uma importação direta.

Ao abrir um projeto sem perfil salvo, o Figmify prioriza a base do `components.json`. Sem essa indicação, usa os imports e, na ausência deles, as dependências declaradas. Se houver várias bibliotecas, elas aparecem juntas. **Opções avançadas → Padrão de geração** permite alterar o perfil de geração. Cada perfil mantém seus próprios vínculos, tokens e componentes cadastrados. A troca preserva os arquivos React, os pacotes instalados e os registries do projeto.

Em **Registries do projeto**, confira as origens disponíveis. Um projeto pode combinar componentes de várias bibliotecas. Para adicionar ou remover origens, abra **Code → Componentes → Registries**. Ao importar um `registry.json` no gerenciador, o Figmify lista as bibliotecas reconhecidas nas dependências dos componentes e mantém a base escolhida.

As duas bases começam com os mesmos componentes e tokens. Para compor componentes, use `asChild` no Radix e `render` no Base UI. Ao sincronizar um tema, o Figmify preserva a base dos componentes locais e avisa se ela divergir do preset. O gerenciador permite criar ou clonar perfis, importar `registry.json` e detectar `components.json`. Ao importar kits comunitários `.fig` de shadcn/ui (como Sitsiilia, Pietro Schirano, Obra e shadcncraft), a auto-descoberta do Code Connect normaliza prefixos organizacionais, preserva vínculos manuais e sinaliza instâncias locais customizadas (`OC /` — Obra Custom) ou itens disponíveis no registry `@shadcn/<item>`.

Em um projeto criado pelo Figmify, trocar para um perfil com componentes que o app não tem pede confirmação e informa quantos faltam. A troca não converte código nem instala pacotes. **Cancelar** mantém o perfil atual. Criar um perfil ou excluir o ativo também muda o perfil do projeto; nesses casos o gerenciador informa quantos componentes faltam, sem perguntar.

### Componentes do shadcn/ui

Ative um perfil **shadcn/ui** ou outro de arquitetura `shadcn-registry` e abra **Code → Componentes → Registries**. À esquerda ficam os registries do projeto: o oficial `@shadcn` e os que estão no `components.json` da raiz. Abrir a tela não consulta a rede. Em monorepos, selecione a pasta da aplicação.

Se faltar o `components.json`, **Inicializar** executa `shadcn init` com a base do perfil. O comando instala pacotes e reescreve a folha de estilo principal, por isso salve seu trabalho no Git antes. **Pedir análise ao agente** prepara um pedido de plano, sem mudar nada.

#### Escolher os registries

1. Clique em **Adicionar registry**. A lista vem do [diretório do shadcn](https://ui.shadcn.com/docs/directory), com uma seleção inicial do Figmify no topo e os demais em ordem alfabética. Filtre por nome ou descrição. **Ver itens** mostra o conteúdo antes de escolher.
2. **Usar no projeto** grava a origem em `components.json`, sem instalar nada. O agente e a CLI passam a usar a mesma lista.
3. Para uma origem fora do diretório, abra **Cadastrar outro endereço** e informe por exemplo `@equipe` e `https://exemplo.com/r/{name}.json` (ou `http://localhost:3000/r/{name}.json`, para testar um registry local; `{style}` é opcional). O Figmify preserva os campos existentes, regrava o JSON com recuo de dois espaços e não substitui nomes existentes. O cadastro não testa o endereço. Para autenticação ou parâmetros, siga a [configuração avançada de namespaces](https://ui.shadcn.com/docs/registry/namespace) no próprio projeto e mantenha credenciais fora do arquivo versionado.
4. **Remover** tira o registry do projeto e mantém os componentes já instalados. Origens com autenticação, parâmetros ou variáveis de ambiente só podem ser removidas no próprio arquivo.

#### Ver e instalar componentes

1. Selecione um registry ou **Todos**, escreva por exemplo `login` e clique em **Buscar**. Deixe o campo vazio para listar tudo e use o tipo para filtrar. A lista mostra 50 itens por vez; **Carregar mais** traz os seguintes. Em **Todos**, um registry que falha é citado sem impedir os demais. Temas, estilos, fontes e exemplos não aparecem.
2. Clique em um item para ver o código, os pacotes, os outros itens que ele usa, a base e os arquivos que ele criaria ou encontraria no projeto. O código aparece como texto e nada é executado; ainda não há prévia visual. A tela avisa quando a base do item é diferente da do projeto. Quando o registry traz instruções, elas também aparecem.
3. Clique em **Revisar instalação**, ou marque vários itens e use **Revisar seleção**. O Figmify simula o comando e mostra os arquivos, os pacotes e as mudanças de CSS. Os arquivos que já existem são mantidos, a menos que você marque **Substituir os arquivos que já existem**. Registries diferentes usam os mesmos nomes, como `ui/button.tsx`: substituir muda o componente em todo o app, e manter pode deixar o item com um visual diferente do esperado. Se o projeto ou o registry mudar depois da revisão, é preciso revisar de novo.
4. Clique em **Instalar no projeto**. Se a instalação de dependências do projeto ainda não foi aprovada, a tela avisa que os pacotes executam código e o botão muda para **Confiar e instalar** (ou **Confiar e inicializar**). Essa confirmação vale só para a ação: **Rodar projeto** continua pedindo a dele. Ao terminar, o Figmify confere se todos os arquivos e pacotes previstos existem e atualiza o catálogo. O código vem de terceiros: confira a origem antes de instalar.
5. Alguns registries, como o Cupertino UI, trazem uma folha de estilo própria, que a CLI cria mas não importa. A tela mostra o `@import` a acrescentar e em qual arquivo. Sem ele, os componentes ficam sem os estilos do registry; com ele, as cores e as fontes de todo o app podem mudar. O aviso volta nas revisões e instalações seguintes até a folha principal importar o arquivo.
6. Vincule os componentes instalados em **Code Connect**. **Pedir ao agente** cria um rascunho no chat, sem anexar a seleção do Canvas.

Essas ações usam `shadcn@4.24.1`, baixado pelo npx, e exigem Node.js e rede. Você pode navegar pelo catálogo enquanto o agente trabalha, mas não alterar os registries, instalar nem inicializar. A versão da CLI é fixa, mas o conteúdo dos registries pode mudar com o tempo. Nos projetos shadcn/ui criados pelo Figmify, `npm run shadcn -- <comando>` usa a mesma versão no terminal e no agente.

**Registry deste projeto** serve para publicar os seus componentes, como explica o [guia do shadcn](https://ui.shadcn.com/docs/registry/getting-started). Com um `registry.json` na raiz, a tela mostra os itens, incluindo os de `include`, e os problemas encontrados. **Gerar arquivos** executa `shadcn build` e grava em `public/r`. A publicação do app fica por sua conta. Sem o arquivo, **Preparar registry com o agente** cria um rascunho no chat.

### Skills e MCPs de cada Design System

**Code → Componentes** reúne **Registries** (só nos perfis shadcn), **Templates** e **Skills e MCPs**, nessa ordem. **Code → Componentes → Skills e MCPs** mostra o conjunto do perfil ativo:

| Design System | Skills | MCPs |
| --- | --- | --- |
| shadcn/ui e perfis `shadcn-registry` | `shadcn` | `shadcn` |
| Demais perfis | nenhuma | nenhum |

**Personalizar conjunto** troca as skills e os MCPs do perfil neste projeto, entre os que o Figmify conhece. **Voltar ao padrão** desfaz a escolha. A instalação e a conexão estão em [Skills e MCPs no agente de Code](code-e-agente.md#skills-e-mcps-do-design-system).

A importação manual em **Design Systems** usa um índice `registry.json`, um arquivo ou JSON colado. Caminhos relativos partem do repositório. O índice padrão usa o estilo New York v4. **Aplicar configuração** aproveita os aliases e a base identificada, sem trocar o índice por um modelo de URL. A importação acrescenta sugestões ao perfil e contabiliza somente novos exports. Itens `registry:ui` e `registry:component` podem entrar como sugestões. Blocos, temas e exemplos continuam disponíveis para consulta pelo agente. O índice não comprova que um componente esteja instalado nem define suas props.

### Conectar uma biblioteca React ao projeto

1. Abra o repositório da aplicação. Em **Design Systems → Gerenciar → Novo Design System**, escolha **Começar do zero**. Use **Pacote npm** para uma dependência instalada ou **Biblioteca local** para componentes do próprio projeto. Informe o prefixo usado nos imports, a estilização e os primitivos reais. Clique em **Criar e ativar**.
2. O perfil começa sem componentes e sem vínculos. Para uma biblioteca instalada, cadastre o nome do componente, o caminho de importação exato e o tipo de exportação. Para `import { Button } from "@studio/ui"`, use `Button`, `@studio/ui` e **Exportação nomeada**. Para `import Button from "@studio/ui/Button"`, use o subcaminho e **Exportação padrão**. As variantes são opcionais. Cadastrar o componente não instala nem executa a biblioteca.
3. Em **Code → Code Connect**, escolha a instância do Figma e o export correspondente. Os componentes TSX detectados no repositório ficam disponíveis diretamente. O scanner reconhece entradas públicas de `package.json` que apontam diretamente ao arquivo TSX. Para reexportações ou caminhos definidos no build, confira o módulo manualmente. Configure propriedades, slots e instruções de uso e salve o vínculo.
4. Em **Canvas & IR**, selecione o frame e confira a cobertura. A contagem indica quais instâncias têm vínculo. Valide o uso do pacote com o build TypeScript, os componentes renderizados e a inspeção da página no Chrome.

Os perfis ficam em `.figmify/design-systems.json`. Esse arquivo tem prioridade sobre a exportação legada `figmify.connect.json`, que não identifica o perfil. Se um projeto usava um perfil que não existe mais (Acme, Material Design 3, Cupertino UI ou Banco Laranja), ele abre com shadcn/ui até você escolher outro perfil. Os perfis personalizados e arquivos `.fig` são preservados. No primeiro salvamento da configuração migrada, o app guarda o JSON anterior em `.figmify/design-systems-backup-<id>.json`.

### Comparar o Figma com o React em Code Connect

1. Em **Code → Code Connect**, escolha o vínculo e confira o componente TSX do repositório, o import e as props. Clique em **Iniciar prévia real** e, se confiar no projeto, confirme a execução local. A comparação e a visão **Componentes React** usam o mesmo servidor Vite.
2. O Figmify abre o app com seu tema e seus estilos. Navegue até a página ou abra o modal em que o componente aparece. **Auto** procura uma instância visível do mesmo export com as props visuais mapeadas (`variant`, `size`, `tone`, `color`, `disabled` e `severity`). Para conferir uma ocorrência específica, use o seletor de instância. **Na página** mostra o contexto e **Focar** enquadra o componente.
3. Compare lado a lado ou use **Sobreposição**. Em **Cores da instância React**, confira os valores sRGB de **Fundo**, **Texto** e **Borda**. Abra **Tipografia**, **Espaçamentos** e **Raio dos cantos** para ver as medidas do Figma e do React. Os grupos com diferenças abrem automaticamente. O painel acompanha mudanças de tema e de CSS. Se as props visuais divergirem, revise a instância ou o vínculo antes de comparar.
4. Ao lado de cada diferença, confira a sugestão de **Token do DS**. O Figmify verifica quais variáveis CSS do projeto têm o valor do Figma no tema atual da instância. Para as medidas, a finalidade também precisa coincidir. Um raio de 12 px, por exemplo, requer um token de raio. Dá preferência ao vínculo do perfil e, se houver uma única opção, já a seleciona. Se várias variáveis forem equivalentes e não houver vínculo, escolha a que representa a intenção do design.
5. Confira o arquivo, a linha e o valor antes e depois da troca. Clique em **Aplicar no código** para uma troca individual ou em **Revisar lote** para escolher várias correções no TSX. Todas as instâncias que usam essa declaração podem mudar. A definição global da variável e os vínculos do perfil permanecem intactos.
6. Aguarde a atualização do Vite. A mensagem **Cor conferida no React** ou **Medida conferida no React** aparece quando a nova medição coincide com o Figma. Confira as diferenças restantes. Aumentar o tamanho da fonte também pode corrigir uma altura de linha proporcional. Se o resultado não for o desejado, clique em **Desfazer**. Para um lote, use **Desfazer tudo**. A ação reverte a última operação feita nesta tela enquanto o arquivo continuar como foi salvo. Se o arquivo ou os tokens mudarem antes da aplicação, use **Reler sugestões** e confira a nova proposta.
7. Em **Fundo no Figma**, escolha um token do código e confira o arquivo e o modo. Mesmo quando o token coincide com o Figma, uma regra CSS ou outra variante pode mudar a cor aplicada. **Vincular cor** salva o mapeamento no perfil. Para uma cor sem variável, use **Criar referência e vincular**. **Ver em Tokens** abre a lista filtrada. Ao voltar para Code Connect, você mantém o rascunho, a rota da prévia e a instância selecionada.
8. Se a origem do estilo for incerta ou faltar um token compatível, use **Pedir ajuste ao agente**. Revise o pedido no chat de **Code** antes de enviar.

#### Analisar todos os vínculos

1. Em **Code → Code Connect**, abra a prévia real na página que deseja conferir. Clique em **Analisar todos** na barra lateral. O relatório considera todos os vínculos salvos do perfil ativo, inclusive os ocultos pela busca. Salve um rascunho antes de incluí-lo.
2. Use **Divergentes** para comparar cores, tipografia, espaçamentos e raios. Pesquise pelo nome no Figma, componente React ou arquivo. O selo **Na página** indica uma ocorrência visível do export correto com as props visuais mapeadas. Para o vínculo da seleção atual do Canvas, o relatório considera a instância selecionada. Os demais usam uma referência dos documentos abertos.
3. **Isolado via Vite** indica uma montagem temporária por ausência de uma ocorrência visível ou por escolha em **Contexto**. O Figmify monta o export real em uma prévia temporária com os estilos do projeto, o tema CSS ativo e as props mapeadas no vínculo. A prioridade é valor fixo, override do Figma, variante e valor padrão do vínculo. São aceitos textos, inclusive `children`, números e booleanos. Fechar o relatório durante a análise cancela as montagens pendentes.
   - O código do componente pode executar efeitos ao montar. A prévia isolada tem DOM próprio. Para reproduzir o tema React, a rota e o estado da aplicação, [configure os providers](#configurar-providers-e-contexto).
   - **Sem diferenças** indica que os valores comparados coincidem. **Incompletos** reúne vínculos sem divergência confirmada que têm medições pendentes. Confira as props obrigatórias, o arquivo e a camada do Figma. Falhas de montagem ficam fora das sugestões de correção.
4. Clique em **Revisar lote completo**. Os filtros afetam a listagem. A revisão apresenta todas as trocas disponíveis, agrupadas por arquivo. Desmarque o que deseja manter e escolha um token nos casos com várias opções. Se dois vínculos compartilham uma declaração, uma troca compatível aparece uma única vez. Alvos conflitantes ficam fora do lote, inclusive quando outra variante já coincide com o Figma.
5. Ao confirmar, o Figmify mede novamente, confere as revisões do TSX e valida o lote antes da primeira escrita. Se a proposta mudou, revise o relatório atualizado. Cada arquivo é substituído uma vez, mesmo com vários componentes. Se uma escrita falhar, o app tenta restaurar os anteriores sem sobrescrever alterações externas.
6. Confira a contagem de correções confirmadas no React após a atualização do Vite. **Analisar novamente** atualiza o relatório. **Desfazer tudo** restaura o último lote inteiro apenas se todos os arquivos continuarem como foram gravados. O histórico de reversão é compartilhado com os ajustes individuais.

#### Configurar providers e contexto

Em **Code → Code Connect → Contexto das prévias** ou no botão **Contexto** do relatório, escolha **Adicionar provider**. Selecione um export TSX do repositório que receba `children`. Adicione quantos forem necessários, do mais externo ao mais interno. Use a seta para alterar a ordem. Por exemplo, se o provider da loja lê o tema, coloque o provider de tema acima dele.

Uma montagem isolada não inclui os providers de `src/main.tsx`. Se um componente depender de um, crie um componente TSX que receba `children` e os envolva com ele, e escolha esse componente em **Contexto**. O app aberto na prévia real sempre usa os providers.

As props opcionais de cada provider recebem um objeto JSON. Use o contrato que o componente do projeto já aceita. Um exemplo para um componente que prepara tema, rota e carrinho é `{"theme":"dark","initialEntries":["/ofertas"],"initialState":{"cart":[]}}`. Esses nomes dependem do projeto. O Figmify fornece `children` automaticamente. Funções, instâncias de stores e objetos de bibliotecas devem ser criados pelo TSX.

Se a aplicação só configura os providers no arquivo de entrada, extraia um componente exportado que envolva os filhos. Em um projeto que já usa React Router e Redux, um exemplo de adaptação seria o seguinte. Ajuste os imports e a fábrica da store ao projeto.

```tsx
import { useState, type ReactNode } from "react";
import { MemoryRouter } from "react-router-dom";
import { Provider } from "react-redux";
import { ThemeProvider } from "./theme";
import { createAppStore, type InitialState } from "./store";

type PreviewProps = {
  children: ReactNode;
  theme: string;
  initialEntries: string[];
  initialState: InitialState;
};

export function PreviewProviders({ children, theme, initialEntries, initialState }: PreviewProps) {
  const [store] = useState(() => createAppStore(initialState));
  return (
    <ThemeProvider theme={theme}>
      <MemoryRouter initialEntries={initialEntries}>
        <Provider store={store}>{children}</Provider>
      </MemoryRouter>
    </ThemeProvider>
  );
}
```

Use uma rota em memória e uma nova store por montagem. O Figmify não importa a sessão aberta na página. O componente e os providers podem executar efeitos e acessar recursos da mesma origem. Use dados de exemplo, sem informações pessoais ou credenciais. A configuração fica no dispositivo por repositório e perfil, fora do `figmify.connect.json`.

- **Salvar e analisar** valida as props e refaz as medições. **Cancelar** descarta as mudanças. Para remover a configuração, clique em **Restaurar padrão** e salve.
- **Isolar todos os vínculos** aplica o mesmo contexto até aos componentes visíveis na página. Use essa opção para conferir uma variante em outra rota ou tema.
- Se um export desaparecer, um provider falhar ou o componente não aparecer em cinco segundos, confira a ordem, as props, a renderização de `children` e os dados iniciais. As demais medições continuam disponíveis.

#### Interpretar as medidas do relatório

- **Divergentes** indica diferenças medidas. Quando o relatório identifica uma declaração única e um token compatível, a correção pode entrar na revisão do lote. Sem uma troca segura, o relatório explica se faltou um token ou uma declaração direta, se há mais de uma origem ou se uma mudança afetaria outras medidas.
- **A conferir** separa valores que exigem contexto. Um botão com `padding-top: 0` pode ter o recuo previsto no Figma por causa da altura e da centralização em flex. O relatório compara o recuo visual com tolerância de meio pixel. Também destaca valores tipográficos iguais aos do pai sem declaração direta confirmada. Essas medidas continuam visíveis e ficam fora da soma de diferenças e do lote automático.
- Se houver várias instâncias visíveis, o relatório prioriza as que correspondem às props mapeadas. Quando as candidatas restantes têm estilos diferentes, o vínculo fica incompleto. Revise suas props ou isole todos os vínculos antes de aplicar alterações nesse export.
- **Rever vínculo** abre o mapeamento para ajustar a referência e as props. **Abrir TSX** leva ao arquivo em **Code → Arquivos**. Salve eventuais rascunhos antes de sair. Depois de ajustar, use **Analisar novamente**.

#### Revisar e aplicar um lote em um componente

1. Escolha os tokens nas linhas da comparação. **Revisar lote** aparece quando há pelo menos uma correção disponível para o componente selecionado. A janela inclui as correções dos grupos recolhidos. Diferenças sem uma origem segura no TSX ou sem um token definido ficam fora do lote.
2. Compare o valor medido no React com o alvo do Figma e confira o arquivo, a linha e a substituição prevista. Uma declaração que controla vários lados aparece uma única vez. Desmarque as trocas que quiser deixar para depois. **Cancelar** ou `Esc` fecha a janela sem gravar nada.
3. Se o tamanho da fonte mudar, alguns tokens em `em` e alturas de linha proporcionais podem mudar de valor. Quando surgir o aviso, desmarque essas medidas e confira-as novamente depois de ajustar a fonte. Se a prévia mudar durante a revisão, reabra a janela.
4. Confirme a quantidade no botão **Aplicar**. O Figmify valida as trocas e grava o TSX uma única vez. Se o arquivo ou os tokens mudarem, ou se houver conflito, nenhuma troca é salva.
5. Aguarde o Vite e confira quantas correções coincidem com o Figma na mesma instância. **Desfazer tudo** restaura o arquivo anterior ao lote. A próxima aplicação substitui essa opção. Uma edição externa do arquivo impede a reversão para preservar o trabalho novo.

**Como interpretar as medidas**

- **Tipografia** compara a primeira família declarada no CSS, o tamanho, o peso, a altura de linha e o espaço entre letras do texto visível. A família declarada não confirma que o navegador carregou a fonte. Se só o peso variar entre os textos, as demais propriedades ainda podem ser comparadas.
- **Espaçamentos** compara os quatro lados do `padding` com o Auto Layout. Com pelo menos dois itens visíveis no fluxo e sem distribuição automática entre eles, compara também a distância no eixo principal com o `gap` de flex ou grid. O painel não infere margens.
- **Raio dos cantos** compara cada canto e agrupa valores iguais que podem ser ajustados juntos. Se um único `borderRadius` ou `padding` afetar lados que precisam de valores diferentes, a troca fica bloqueada.
- O painel converte medidas compatíveis para pixels. **Sem comparação** indica que falta um valor confiável, como em textos com tamanhos mistos, altura de linha automática ou raio em porcentagem.

O ajuste direto requer uma única declaração identificável na raiz HTML retornada pelo componente TSX. O Figmify reconhece valores literais de `style`, inclusive em um ternário simples, e classes Tailwind estáticas compatíveis em `className`, como `px-4`, `text-sm` e `rounded-lg`. Em `padding: "8px 10px"`, por exemplo, é possível trocar apenas os 10 px horizontais por `var(--space-md)` preservando os 8 px verticais. Estilos em arquivos CSS separados, expressões calculadas e classes geradas dinamicamente exigem revisão manual ou assistida.

A medição usa os estilos calculados de uma única raiz visível. A comparação de cores requer cores sólidas opacas. Gradientes, transparência, texto multicolorido e bordas de várias cores exigem revisão visual. Sem um projeto React com Vite, ou com um componente disponível apenas no perfil, ainda é possível revisar o vínculo e os tokens. A medição fica indisponível até o componente real estar montado.

### Componentes React no Code Connect

O Code Connect tem duas visões, escolhidas no topo da barra lateral: **Vínculos Figma**, que parte das camadas, e **Componentes React**, que parte dos exports do repositório e do perfil, mesmo sem um `.fig` aberto.

Em **Code → Code Connect → Componentes React**, busque pelo nome ou pela importação. A leitura local identifica exports e props em arquivos `.tsx`. Não é preciso manter um servidor de catálogo.

Em **Props**, configure os valores e clique em **Adicionar ao template**. A tela continua no componente, para você juntar outros. Abra **Code → Componentes → Templates** para incluir mais itens, ajustar os valores e a ordem, dar um nome e salvar. O template fica neste dispositivo, separado por repositório e perfil. A composição em edição continua ao navegar entre as abas, mas só **Salvar template** a mantém depois de fechar o app ou trocar de projeto ou perfil. Para reutilizá-lo, copie o JSX com imports ou prepare uma mensagem em **Usar no agente**. Confira as propriedades obrigatórias. Se um export sair do catálogo, substitua ou remova o item ausente antes de reutilizar a composição. Os templates de código são independentes dos modelos de projeto da tela inicial.

A lista marca com um ícone os componentes que já têm vínculo. **Vincular ao Figma** preenche a camada que estiver esperando um componente em **Vínculos Figma** ou começa um vínculo novo, e pede confirmação antes de descartar uma edição não salva. Essa edição continua ali enquanto você visita outras abas de Code. Os nomes em **Vinculado a** abrem cada vínculo, e **Ver componente**, no topo de um vínculo, faz o caminho de volta. **Usar em Code** prepara um pedido ao agente, e **Copiar JSX** copia o código com o import.

A barra lateral separa os componentes do **Design System** (arquivos dentro do escopo do perfil ativo e itens do perfil) dos demais **Componentes do projeto** (como `App` e seções de página). O palco de prévia ocupa a área principal e indica explicitamente se está exibindo **Prévia real (App + Inspetor React)**, **Prévia simulada** do perfil ou o estado sem prévia estática. No cabeçalho do componente, os atalhos de ícone abrem o **modal de Props** (incluindo props em execução no DOM) e levam diretamente ao código em **Code → Arquivos** (inclusive arquivos de dependências instaladas em `node_modules`, em modo somente leitura).

Para inspecionar componentes reais de um projeto React + Vite, clique em **Iniciar prévia real** e confirme a execução local. O Figmify executa a aplicação completa (`index.html`) com a configuração Vite do repositório em `127.0.0.1` sem alterar arquivos do projeto e sobrepõe um inspetor visual da árvore React (estilo React DevTools): rola e destaca o componente selecionado no DOM, navega entre múltiplas instâncias (`1 / N`), mostra as props em execução no modal de Props, permite clicar em qualquer elemento da tela no modo **Inspecionar**, alterna entre **Na página** e **Focar** (zoom no componente) e ajusta o viewport real (`1440`, `768`, `390`). Iniciar a prévia real para componentes do projeto mantém a prévia de Design System dos primitivos (ex.: `Button`) inalterada por padrão, com alternador explícito **Design System / No app**. Componentes que existem só no perfil, sem arquivo correspondente no repositório, aparecem sempre como **Prévia simulada**. Em um projeto recém-criado pelo Figmify, a prévia já vem aprovada. A aprovação vale enquanto `package.json` e os arquivos de configuração do Vite não mudarem, e acrescentar um deles também conta como mudança. Ela não cobre `dev-mocks.ts` nem a configuração do PostCSS, que também executam código na prévia. A conferência acontece ao iniciar: com a prévia aberta, o Vite recarrega sozinho uma configuração alterada, como faz o `npm run dev`, e a nova confirmação só vem no próximo início. Se a configuração do Vite não puder ser conferida, por exemplo por ser um link simbólico, a confirmação é pedida a cada início. O processo é encerrado automaticamente ao trocar de projeto/repositório ou fechar o app.

Para conferir um tema no componente instalado, abra **Tema shadcn** e escolha **React do projeto**. A amostra inicial do **Canvas** funciona offline. Selecione o componente pelo nome e pelo arquivo TSX. Se a prévia ainda estiver parada, clique em **Iniciar prévia real** e confirme a execução se confiar no repositório. O Figmify reaproveita o servidor do Code Connect quando ele já está ativo. A prévia executa o app e monta o componente em um documento temporário com os [providers configurados](#configurar-providers-e-contexto). Se a montagem falhar, a amostra do Canvas continua disponível.

Use **Atual** e **Proposta** para comparar o tema do Canvas e os ajustes nas mesmas condições, em **Claro** ou **Escuro**. Só as variáveis CSS que o componente usa afetam o resultado. Por exemplo, um botão pode adotar a nova cor e manter a altura definida no TSX. O aviso de contraste avalia as cores do tema. Voltar para **Canvas** ou fechar o diálogo descarta a prévia do tema sem gravar arquivos nem interromper o Code Connect.

Ao trocar de repositório, o Figmify encerra eventual prévia real em execução e carrega os perfis e vínculos do novo projeto. Arquivos de design abertos continuam no espaço de trabalho.
