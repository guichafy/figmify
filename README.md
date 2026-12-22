# <img src="src/assets/figmify.svg" width="36" height="36" align="center" alt=""> Figmify

No **Figmify**, abra ou crie um projeto para desenhar telas, importar arquivos `.fig`, associar camadas aos componentes do seu Design System e gerar código.

O aplicativo usa Tauri v2, Rust, React 19, TypeScript e Tailwind CSS v4. A leitura do formato Kiwi é local e dispensa a API do Figma. O Code Connect, o Storybook e a integração com o Devin CLI via ACP completam o fluxo.

A identidade do aplicativo usa o identificador `dev.figmify.app`, a pasta de projeto `.figmify/`, o arquivo `figmify.connect.json` e metadados próprios nos documentos `.fig`.

## Abrir ou criar um projeto

O aplicativo desktop começa em **Projetos**. Use **Abrir projeto** e escolha uma pasta existente ou clique em um projeto recente. O Figmify carrega os arquivos `.fig` da raiz da pasta, identifica bibliotecas pelo sufixo `.ds.fig` e lê os perfis, vínculos e componentes do repositório. Se a pasta estiver vazia, crie um documento no Canvas ou use **Abrir .fig**.

Para **Criar projeto**, escolha uma das três opções, dê um nome ao projeto e indique onde criar a nova pasta.

- **Em branco** cria uma tela vazia para desktop, tablet ou celular.
- **Usar template** permite selecionar um Design System e conferir a prévia de Login, Painel ou Checkout. Os templates usam a cor da marca e os componentes disponíveis no perfil. O perfil Acme Design System também oferece Acme Checkout. Use **Gerenciar** para configurar um perfil. Para criar um template com um perfil específico de outro projeto, abra esse projeto antes de voltar a **Projetos**.
- **Importar do Figma** usa uma cópia local `.fig`. O arquivo original permanece intacto.

Clique em **Criar projeto** para abrir o Canvas. A nova pasta contém `Telas.fig`, o perfil escolhido em `.figmify/design-systems.json` e, nos exemplos com biblioteca, `Biblioteca.ds.fig`. Use **Salvar .fig** para gravar as alterações do documento. A lista de recentes guarda somente os caminhos neste computador. Remover um item da lista mantém a pasta no disco.

Na barra superior, **Projetos** permite trocar de projeto ou voltar ao editor. O botão com o ícone de repositório troca apenas a pasta de código e os perfis associados. **Abrir .fig** adiciona um arquivo ao espaço de trabalho atual e edita esse arquivo no próprio local.

O Figmify pede confirmação antes de descartar alterações não salvas: ao trocar de projeto, remover um documento, reabrir um arquivo ou fechar o aplicativo com a janela ou ⌘Q. Encerrar pelo Dock ou desligar o macOS fecha o app sem perguntar. Salvar um `.fig`, exportar uma imagem ou um PDF e exportar o `figmify.connect.json` substituem o arquivo somente depois que o conteúdo novo está inteiro no disco.

Para que um arquivo ou uma colagem pequena não esgote a memória, o Figmify recusa `.fig` cujo conteúdo passe de 1 GiB descompactado no ZIP, de 512 MiB no bloco de dados (16 MiB no de schema) ou de cerca de 2 GiB em memória depois de decodificado. Um `figmify.connect.json` que seja um link simbólico também é recusado.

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

## Do pedido à tela

O projeto abre em **Canvas & IR**. O painel da direita reúne **Chat**, **Design**, **Protótipo**, **Inspect** e **IR & Audit**. Para experimentar sem credenciais, ative **Usar simulador local** nas configurações e crie um projeto com **Usar template → Acme Design System → Acme Checkout**.

1. Em **Chat**, peça “Crie uma tela de login” ou selecione uma camada e descreva o ajuste. O agente edita o Canvas local pela ponte MCP. A criação com `compose_frame` insere até 128 camadas em uma transação. Confira o resultado e use desfazer ou refazer no Canvas. **Copiar p/ Figma** copia a seleção e **Salvar .fig** grava o documento local. A integração não publica no Figma online.
2. Clique em **Implementar** para preparar um pedido em **Code** com a seleção atual. Revise antes de enviar. Também é possível iniciar pelo inspetor, Code Connect, Storybook ou Tokens. Clique na linha de camadas e tokens para inspecionar o contexto. Desmarcar **Anexar** omite a seleção do pedido. O MCP do Figmify continua disponível se habilitado.
3. Cada área tem rascunho, histórico, permissões e sessão ACP próprios. A seleção e o Design System são comuns às duas áreas. Um pedido pode ser executado por vez. Quando houver uma permissão pendente, clique na área sinalizada no menu. **Enter** envia o pedido e **Shift+Enter** quebra a linha.

### Protótipos navegáveis

A aba **Protótipo** liga as telas de uma mesma página do arquivo `.fig`, como no Figma, e simula a navegação sem gerar código.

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

Overlays, rolagem, variáveis, condições e gatilhos de teclado criados no Figma ficam preservados ao salvar e aparecem na aba, mas ainda não são reproduzidos. Smart Animate e as demais transições sem suporte são reproduzidas como dissolver. As próximas etapas estão nas especificações da [fase 2](docs/superpowers/specs/2026-12-21-prototipo-fase-2-design.md) e da [fase 3](docs/superpowers/specs/2026-12-21-prototipo-fase-3-design.md).

### Conectar uma biblioteca React ao projeto

1. Abra o repositório da aplicação. Em **Design Systems → Gerenciar → Novo Design System**, escolha **Começar do zero**. Use **Pacote npm** para uma dependência instalada ou **Biblioteca local** para componentes do próprio projeto. Informe o prefixo usado nos imports, a estilização e os primitivos reais. Clique em **Criar e ativar**.
2. O perfil começa sem componentes e sem vínculos. Para uma biblioteca instalada, cadastre o nome do componente, o caminho de importação exato e o tipo de exportação. Para `import { Button } from "@mui/material"`, use `Button`, `@mui/material` e **Exportação nomeada**. Para `import Button from "@mui/material/Button"`, use o subcaminho e **Exportação padrão**. As variantes são opcionais. Cadastrar o componente não instala nem executa a biblioteca.
3. Em **Code → Code Connect**, escolha a instância do Figma e o export correspondente. Os componentes TSX detectados no repositório ficam disponíveis diretamente. O scanner reconhece entradas públicas de `package.json` que apontam diretamente ao arquivo TSX. Para reexportações ou caminhos definidos no build, confira o módulo manualmente. Configure propriedades, slots e instruções de uso e salve o vínculo.
4. Em **Canvas & IR**, selecione o frame e confira a cobertura. A contagem indica quais instâncias têm vínculo. Valide o uso do pacote com o build TypeScript, os componentes renderizados e a inspeção da página no Chrome.

Os perfis ficam em `.figmify/design-systems.json`. Esse arquivo tem prioridade sobre a exportação legada `figmify.connect.json`, que não identifica o perfil. Se um projeto usava o perfil de demonstração Banco Laranja, ele abre com Acme até você escolher outro perfil. Os perfis personalizados e arquivos `.fig` são preservados. No primeiro salvamento da configuração migrada, o app guarda o JSON anterior em `.figmify/design-systems-backup-<id>.json`.

### Implementar e conferir em Code

- **Arquivos** abre a árvore do repositório selecionado em modo de leitura. Escolha um arquivo e use **Pedir ao agente** para preparar uma mensagem com o caminho relativo. Atualize a árvore após alterações externas. O leitor aceita texto UTF-8 até 1 MiB e 20 mil linhas. Exibe até mil entradas por pasta e omite caminhos ocultos, links simbólicos e pastas de dependências e build.
- **Code Connect** vincula componentes, imports, variantes, props e slots do Design System. As notas de uso ficam disponíveis ao agente. A IR e o MCP resolvem a mesma instância, priorizando valor fixo, override, variante e valor padrão, nessa ordem. O agente recebe os vínculos da seleção e instruções para verificar os imports e as APIs no repositório. Salvar e remover vínculos atualiza o perfil do projeto. **Exportar JSON** também grava uma cópia do perfil ativo em `figmify.connect.json`.
- **Figma e prévias** reúne a referência, as versões do agente, a comparação e os blocos de código. O agente pode editar o repositório sem incluir blocos na resposta. Sem uma aba compartilhada, para implementações com seleção o agente recebe um caminho exclusivo em `.figmify/preview-<id>.png` para uma captura a 1x (até 8 MiB e 32 megapixels). Se não puder capturar, pode retornar uma aproximação HTML estática e isolada. A lista de versões é temporária e separada por seleção. As capturas gravadas no repositório permanecem no disco.
- **Navegador** mostra o site em execução. Inicie o servidor do projeto e abra uma URL local com porta, como `http://localhost:5173/checkout`. São aceitos `localhost`, `127.0.0.1` e `[::1]`. As portas do app (1420) e de depuração são reservadas. O limite de 8.192 bytes vale para a URL completa, incluindo os parâmetros e o fragmento após `#`, tanto ao abrir o site quanto ao capturar a imagem. A página pode carregar scripts e outros recursos externos. Use um projeto de confiança.

O navegador controla uma aba do Chrome com perfil temporário. Clique na página para interagir, use **Esc** para voltar ao endereço e escolha o tamanho da janela no seletor. A opção **Seleção** usa as medidas do Figma quando cabem em 3840 × 2160 px. **Comparar com Figma** obtém um PNG da aba. Também é possível importar PNG ou JPEG em **Figma e prévias**. Use **Diferença** em 100% para verificar a sobreposição. Áreas pretas representam pixels iguais no tamanho exibido. Confira avisos de redimensionamento, fontes e imagens.

Ao abrir a prévia, o Figmify espera o Chrome ativar a página antes de consultar o histórico. Se houver um redirecionamento local, ele usa o endereço de destino. Essa espera não recarrega a página nem consome as tentativas de recuperação da imagem.

Quando o Chrome confirma uma navegação ou mudança de rota durante uma captura, o Figmify descarta a imagem anterior e pede uma nova. O mesmo vale para a comparação com o Figma e para o salvamento da prévia. Essa troca não repete cliques ou recargas e não consome as tentativas de recuperação. O Chrome decide a posição de rolagem após uma recarga. Cada comparação restaura a posição que encontrou na página ao iniciar a medição.

Se o Chrome falhar ao enviar a imagem, o navegador mantém a última prévia visível e tenta atualizá-la mais três vezes, com intervalos de 0,5 s, 1 s e 2 s. Quando a janela ou a aba do navegador está oculta, as tentativas ficam em pausa. Se a falha persistir, cada clique em **Tentar novamente** solicita uma imagem. Assim que uma nova imagem chega, a atualização contínua é retomada. A recuperação preserva a página aberta, a rolagem e a sessão do agente.

**Compartilhar com o agente de Code** vem marcado para agentes locais. Desmarque antes de abrir se quiser manter o site fora da sessão. O [Chrome DevTools MCP](https://github.com/ChromeDevTools/chrome-devtools-mcp) pode ler e controlar a página, inclusive console e rede. Evite credenciais e outros dados sensíveis. O simulador e o modo `--cloud` não recebem esse servidor.

Com o Chrome compartilhado, o Figmify verifica localmente os arquivos da implementação no início e no fim de cada pedido em **Code**. Rolagem, animações, redimensionamento e mudanças de conteúdo na aba, por si só, não criam uma prévia. Se os arquivos voltarem ao estado inicial, o app também descarta a captura, mesmo que o ACP tenha registrado uma edição.

Quando há uma mudança nos arquivos, o app salva a captura final em `.figmify/preview-<id>.png` e mostra o caminho no chat se o ACP registrou uma edição ou se a imagem mudou. Assim, uma edição pelo terminal pode gerar uma prévia mesmo sem registro no ACP e sem uma seleção no Figma. O PNG salvo preserva a posição e o instante da aba no fim do pedido. A medição com o Figma é independente e pode aparecer no chat mesmo quando nenhuma prévia é salva.

A verificação compara os caminhos e o conteúdo de arquivos de código, estilos, dados e recursos web. Ela ignora links simbólicos, pastas ocultas como `.figmify`, dependências em `node_modules` e saídas como `dist`, `build` e `coverage`. Apenas o resumo local é mantido durante o pedido. Se a leitura falhar ou exceder 50 mil entradas ou 256 MiB de arquivos verificados, o chat avisa e o app pula o salvamento automático. Pedidos cancelados e páginas abertas sem compartilhar também ficam de fora. Se o PNG passar de 8 MiB, a prévia fica apenas no histórico da sessão.

O ACP negocia servidores ao iniciar a sessão. Abrir ou fechar uma página compartilhada encerra a sessão de Code. O chat permanece visível, mas o agente se reconecta no próximo pedido sem o histórico anterior. A sessão do Canvas continua aberta. **Inspecionar e corrigir** prepara um pedido para conferir a página atual, ajustar os arquivos e validar o resultado na mesma aba. Revise e envie. A indicação de MCP enviado à sessão confirma a configuração enviada ao agente. Confira na conversa quais ferramentas ele realmente usou.

### React com Vite e Fast Refresh

Ao entrar em **Code** e depois de um pedido, o Figmify lê o `package.json` e a configuração do Vite na raiz do repositório. A análise é local e não executa o projeto. Se faltar o plugin, **Arquivos** e **Navegador** oferecem **Configurar Fast Refresh**. Você pode dispensar o aviso até voltar a Code.

1. Abra **Configurar Fast Refresh** e confira a pasta, os arquivos e o comando. Use a instalação em projetos de confiança. **Cancelar** mantém os arquivos intactos.
2. **Aplicar configuração** reutiliza o plugin React ou SWC declarado. Quando é preciso instalar `@vitejs/plugin-react`, o app identifica npm ou pnpm, usa npm se não houver indicação e desativa os scripts de instalação. O gerenciador pode acessar o registro e atualizar `package.json`, o arquivo de dependências travadas e `node_modules`. Se a instalação falhar, confira as dependências antes de tentar novamente.
3. O app cria `vite.config.mjs` ou acrescenta o plugin a uma configuração ESM estática existente, preservando os outros plugins e opções. Em configurações dinâmicas, HMR desativado ou gerenciadores conflitantes, siga o aviso para revisar o projeto. Se a configuração mudar após a análise, verifique novamente antes de aplicar.

Se o servidor já estiver aberto, o Vite pode recarregar uma vez ou exigir um reinício para reconhecer o plugin. Em edições compatíveis de componentes React, o Fast Refresh ajuda a manter a rolagem, as animações e o estado. Alterações que remontam componentes ou exigem uma recarga ainda podem reiniciar esse estado.

### Comparação automática em Code

1. Selecione uma tela no **Canvas & IR**, clique em **Implementar** e abra **Code → Navegador**. Com uma seleção visível de até 3840 × 2160 px, a página abre por padrão no tamanho da seleção. Para recuperar esse tamanho, use o botão **Usar** com as dimensões do frame.
2. Abra o servidor local com o compartilhamento marcado, mantenha a seleção anexada e ative o MCP do Figmify. Confira se a página corresponde à seleção. A medição volta ao início da página automaticamente. Em **Inspecionar e corrigir**, revise e envie o pedido. As permissões do agente continuam valendo. Em **Manual**, confirme cada operação que o agente solicitar.
3. O Figmify mede a página antes de enviar o pedido. O Devin recebe as áreas divergentes, a geometria, os estilos renderizados pelo Canvas e amostras de cor. Após editar o projeto, ele é orientado a esperar a atualização e conferir a mudança na mesma aba com o Chrome DevTools MCP antes de chamar `compare_preview_to_figma` com `{}`. Se não conseguir confirmar a atualização, deve suspender os ajustes e pedir autorização no chat antes de recarregar. A orientação é tentar até três rodadas, parar sem progresso ou ao atingir até 0,2% sem problemas relevantes. A ferramenta aceita até seis consultas por pedido.
4. Ao final, o Figmify repete a medição. Confira a variação no chat. Para ver as camadas de uma versão salva, abra **Figma e prévias → Comparar** e expanda **Diferença visual**. O contador de consultas MCP distingue as chamadas ao comparador feitas pelo agente das duas medições automáticas. Sem o MCP ao vivo do Figmify, o agente não consegue pedir medidas intermediárias.

**Comparar com Figma** também mede manualmente, inclusive sem compartilhar com o agente. A referência é o Canvas DOM/SVG da seleção local na hora do pedido. O app renderiza essa referência em um Chrome temporário separado, sem scripts do documento nem acesso à rede. A página de implementação não recebe o desenho. O relatório compara PNGs na escala 1×, compondo transparência sobre branco. Cada pixel com diferença maior que 16 em algum canal RGB entra uma vez no total. As regiões podem se sobrepor e a lista é limitada às 12 mais divergentes entre as camadas analisadas. A sobreposição usa a mesma imagem de referência do relatório.

**Comparar com Figma** e o chat de Code reutilizam a última imagem de referência do Canvas em memória. Comparar outro documento, outra camada, novas dimensões ou conteúdo visual diferente, inclusive uma imagem substituída, gera uma nova referência. Trocar de projeto ou repositório e fechar o documento de referência também libera essa imagem. Cada comparação captura o site novamente. As medições e o limite de consultas MCP são independentes por pedido.

Todas as medições 1×, inclusive as de `compare_preview_to_figma`, usam a origem da página e dos painéis roláveis. O Figmify oculta as barras de rolagem durante a leitura e estabiliza os efeitos CSS e Web Animations. Para ciclos contínuos, usa o estilo base. Para animações finitas que mantêm o último quadro, usa o estado final. Depois, restaura a rolagem e os efeitos da aba. Em **Comparar**, a sobreposição usa os pixels medidos. Em **Preview**, você vê a captura original da versão.

Se duas capturas com intervalo de pelo menos 100 ms ainda diferirem, o Figmify suspende aquela medição. O Devin recebe um aviso para evitar ajustes baseados no movimento. A prévia continua disponível. Tente medir novamente quando a página se estabilizar. Mudanças lentas ou intermitentes, como um relógio que atualiza a cada segundo, podem escapar desse intervalo. Fontes ausentes e dados diferentes ainda podem influenciar o resultado.

Tamanhos diferentes permitem uma sobreposição manual sem pontuação. Verifique separadamente acessibilidade, comportamento e responsividade.

### Copiar e colar entre o Figma e o Figmify no macOS

No Figma, selecione um frame ou uma camada e pressione **⌘C**. No Figmify, clique no Canvas e pressione **⌘V**, ou use **Colar do Figma** para escolher o nome da seleção. O Figmify cria um documento separado. Se estiver editando um texto, pressione **Esc** antes de copiar a camada.

Para enviar de volta, selecione a camada no Canvas do Figmify e use **⌘C** ou **Copiar p/ Figma**. Cole com **⌘V** no canvas do Figma. Para conferir o resultado, expanda o frame em **Layers** e selecione um texto para editar.

Para levar vários frames juntos, limpe o filtro de camadas e clique em **Copiar** ao lado do nome da página em **Layers**. O número indica quantos itens de nível superior serão copiados. Cole uma vez no Figma para manter a distância e o alinhamento entre os frames.

#### Colar usando apenas o arquivo de origem

1. Salve uma cópia local do projeto no Figma. No Figmify, abra **Colar do Figma**, clique em **Usar somente um .fig** e escolha a cópia.
2. Cole na janela de importação ou feche a janela e use **⌘V** no Canvas. A faixa superior mostra qual arquivo está ativo. Esse modo usa o conteúdo da seleção e procura as imagens ausentes exclusivamente no arquivo indicado, sem recorrer ao cache, a arquivos avulsos ou a outros documentos abertos.
3. Se faltarem imagens no arquivo escolhido, a importação é interrompida antes de criar o documento. Troque a origem e repita a colagem. Salve o documento importado para incorporar as imagens ao novo `.fig`.

A escolha vale para as próximas colagens nesta sessão até clicar em **Voltar ao automático**, trocar de projeto ou reiniciar o Figmify. A abertura normal de arquivos continua com a busca automática.

#### Busca automática

A integração com o Figma usa os dados da seleção e os arquivos `.fig` locais. O Figmify não consulta a API do Figma, não requer token e não lê nem grava cache de imagens. Quando a origem exclusiva está desativada, a busca automática lê diretamente os arquivos `.fig` abertos e confere cada imagem pelo conteúdo. Uma seleção anterior, uma alteração em memória ou um PNG avulso na mesma pasta não servem de fonte.

Se o aviso de imagens ausentes continuar, salve uma cópia local no Figma e clique em **Usar .fig de origem** no Figmify. Escolha o `.fig` que contém as imagens. O Figmify pode ler as imagens de variantes sem abrir outro documento nem alterar o original. Salve o documento recuperado para incorporar as imagens ao `.fig`. Uma referência sozinha não contém os pixels da imagem.

#### Imagens e componentes

Para substituir um preenchimento, selecione a camada no painel **Design** e use **Usar imagem** ou **Trocar imagem**. Escolha **Preencher** para cobrir a área ou **Ajustar** para mostrar a imagem inteira. As alterações aceitam desfazer e refazer.

Máscaras do Figma recortam as camadas acima delas no Canvas, na reprodução de protótipos e na exportação. O recorte usa a transparência da máscara. Máscaras de contorno ou de luminância podem aparecer diferentes do Figma.

Ao copiar uma instância com seu componente disponível no Figmify, ele acompanha a seleção no canvas interno do Figma, com o conjunto de variantes, se houver. O mesmo vale para as instâncias que estão dentro dela e para os componentes que elas usam, com imagens, vetores, máscaras e restrições. Os componentes podem estar em outro arquivo aberto. Use os seletores de variante no painel **Design**. O conjunto também volta com a instância para o Figmify. Isso mantém as opções locais sem publicar uma biblioteca na conta do Figma. O Figma pode oferecer **Restore Component** para colocar o mestre no canvas. Quando o componente está ausente ou a estrutura dos filhos diverge do mestre, o Figmify conserva as camadas como frames editáveis com a referência de origem. Se você usar **Create component** no Figma, o novo componente mestre tem prioridade sobre a referência anterior.

As camadas de uma instância lida do `.fig` seguem o componente. Aparência, textos e visibilidade podem mudar em cada instância e são gravados como alterações dela. Excluir uma dessas camadas a oculta. Para adicionar, agrupar, duplicar ou mover camadas para dentro ou para fora dela, use **Desvincular instância** no painel **Design**. A posição e a rotação de uma camada interna são preservadas no Figmify, mas o Figma pode recalculá-las a partir do componente.

Camadas duplicadas ou desvinculadas ainda perdem o que o Figmify não representa, como traço pontilhado, alinhamento do traço, arcos de elipse e itálico em parte de um texto. As camadas originais mantêm esses detalhes ao salvar.

O Figmify mantém os textos editáveis e reaproveita os glifos originais quando o texto e suas métricas são preservados. Quando precisa recalculá-los, usa a [Inter 3.19](https://github.com/rsms/inter/releases/tag/v3.19) incluída no aplicativo sob a [licença SIL Open Font License](src-tauri/fonts/Inter-LICENSE.txt). Outras fontes e quebras automáticas de linha podem ter diferenças visuais.

### Conectar o projeto ao Storybook

Selecione a pasta do projeto e inicie o Storybook. Na aba **Storybook**, cole a URL do servidor ou o link de uma story e clique em **Conectar**. Em **Componentes**, use **Ver story** para abrir a versão publicada de um componente identificado no repositório. O **Code Connect** usa o ID da story encontrada no catálogo.

Se o Storybook restringir a exibição dentro do aplicativo, clique em **Abrir no navegador**. Para comparar lado a lado no app, use o **Workbench** ou conecte a publicação estática do Storybook servida por HTTP com permissão para incorporar a prévia.

Ao trocar de repositório, o Figmify desconecta o Storybook anterior e carrega os perfis e vínculos do novo projeto. Arquivos de design abertos continuam no espaço de trabalho.

### Skills e revisão

O Figmify mantém verificações locais por repositório e Design System. Ao concluir uma execução real com seleção anexada, atividade de ferramentas ou escrita de arquivos e sem falhas de ferramentas reportadas, registra os sinais da auditoria da seleção. Sinais recorrentes reforçam verificações de mapeamentos, cores, tokens e layout em pedidos futuros. Isso mede recorrência e não certifica a qualidade do código.

Em **Comparar**, registrar **Layout**, **Tipografia** ou **Cor** salva uma preferência de revisão imediata e prepara uma correção no chat. A aba **Skills** permite inspecionar a origem, desativar ou excluir cada regra. Regras excluídas podem ser aprendidas novamente. O histórico guarda contagens, preferências e datas na pasta de dados locais do aplicativo em `dev.figmify.app/skills-v1`. As instruções vêm de um catálogo controlado. O histórico de skills não armazena código, prompts ou imagens.

### Inspecionar a sessão do Devin

No chat de **Canvas & IR** ou de **Code**, selecione o repositório e clique na faixa **Sessão ACP** abaixo da barra do agente. Use **Conectar agente** para consultar a sessão sem enviar um pedido. Depois de conectar, a faixa mostra o modelo informado pelo agente e, quando disponível, a porcentagem de contexto ocupada.

- **Opções da sessão** mostra a configuração atual e as alternativas que o agente anunciou. Expanda **Modelo** para buscar por nome ou ID. Modo do agente, raciocínio, velocidade e outras opções dependem da versão, da conta e do agente. O modo do agente é independente da escolha entre **Canvas & IR** e **Code**.
- **Janela de contexto** mostra uso e capacidade em tokens quando o ACP envia `usage_update`. Se houver apenas uma opção de tamanho, o painel mostra esse valor. Sem esses dados, o tamanho fica indisponível. Os tokens de entrada e saída da resposta aparecem separadamente na conversa, junto do modelo selecionado ao enviar e das skills do Figmify que entraram no pedido.
- **Recursos da sessão** reúne os comandos, skills por comando, plugins ativos e capacidades anunciadas. **Devin CLI local** consulta `devin skills list --json` e `devin mcp list --json` no diretório da sessão. Use **Atualizar** após mudar a configuração local. Uma skill listada pode nunca ter sido invocada. Um MCP habilitado pode estar indisponível. A consulta local fica desativada no Cloud, no simulador e em outros agentes.
- **Figmify** mostra as ferramentas oferecidas pelo MCP integrado e as verificações habilitadas no projeto. Gerencie essas verificações em **Skills**. O painel omite argumentos de servidores, URLs, variáveis de ambiente e credenciais do inventário.
- **Conexão** distingue o modelo solicitado do modelo confirmado pela sessão. Em **Configurar**, o campo **Modelo solicitado** sugere IDs anunciados pela conexão atual. Alterar a configuração do agente encerra as duas sessões e fecha o navegador do projeto, com a exceção abaixo. No Devin Cloud, as opções locais de modelo e tipo de agente são ignoradas.

### Permissões do Devin local

Em **Configurar agente → Modo de permissão do Devin**, escolha como o agente pode agir em Canvas e Code. A escolha vale enquanto o Figmify estiver aberto. Alterar apenas o modo preserva a página do Chrome e as mensagens visíveis. Os dois agentes recebem sessões novas no próximo pedido, sem o contexto anterior. O app mantém as configurações globais do Devin intactas.

| Modo | Comportamento |
| --- | --- |
| **Manual** (padrão) | Você aprova cada gravação de arquivo solicitada ao Figmify via ACP e decide os demais pedidos de permissão que o Devin encaminhar. |
| **Edit** | O Devin pode gravar arquivos no projeto sem confirmação do Figmify. As demais ações seguem as regras de permissão do agente. |
| **Smart** | O Devin libera edições no projeto e avalia outras ações antes de executá-las. Pode pedir confirmação. |
| **Bypass** | Com confirmação explícita ao salvar, permite ao agente executar comandos e ferramentas sem pedir aprovação individual. Ao trocar de repositório, volta para Manual. A geração de templates em uma pasta temporária também usa Manual nesse caso. |

O [Devin aplica as regras da organização](https://docs.devin.ai/cli/reference/permissions) em todos os modos. O seletor é exclusivo do Devin local com ACP, fora do simulador, Cloud e sandbox. O app confere o modo anunciado ao conectar e antes de enviar. Manual e Edit usam o modo de edição `accept-edits` anunciado como Code pelo ACP. Em Manual, o Figmify também intercepta `fs/write_text_file` antes de gravar. Essa proteção cobre as gravações delegadas ao app pelo ACP. Comandos de shell e ferramentas externas têm suas próprias permissões. O cartão de permissão mostra um resumo dos argumentos quando disponíveis.

Se o resumo cortar um comando do terminal, abra **Ver comando completo**. Para revisar o código de `evaluate_script` do Chrome DevTools MCP, abra **Ver função JavaScript completa**. Expandir ou recolher o texto mantém o pedido pendente. **Permitir uma vez** vale apenas para aquele pedido. O Figmify oculta comandos e funções em que detecta credenciais e avisa quando o texto excede 256 KiB.

### Conexão e limites

O padrão é `devin acp`. As configurações aceitam outro executável e argumentos compatíveis com ACP v1 via stdio. O simulador oferece modelos editáveis de exemplo e uma prévia HTML/TSX limitada a 128 camadas, com suporte parcial a imagens e efeitos. Não executa inferência nem alimenta o aprendizado automático.

A ponte ao vivo só permite edição durante uma execução de design. Os callbacks ACP de escrita são bloqueados nesse modo. Em código, os callbacks ficam restritos ao repositório e o MCP do Figmify permite apenas leitura. Essas restrições não isolam o processo do agente nem ferramentas externas que ele controla. Revise as permissões do CLI e do repositório. O parser funciona offline, mas um agente conectado pode enviar o contexto ao provedor.

## Arquitetura & Funcionalidades

- **Parser Offline `.fig` & Clipboard Kiwi (`src-tauri/src/figma/`)**
  - Decodificador dinâmico em Rust puro para o schema binário **Kiwi** (varint, ZigZag, float32 rotacionado de Evan Wallace, structs, messages, enums) + descompressão automática **Zstd / raw DEFLATE / Zlib**.
  - Suporta múltiplos `.fig` simultâneos no mesmo workspace (ex.: `DesignSystem.fig` + `Screens.fig`) com resolução cruzada local de instâncias por `componentKey` e nome canônico, além de colar direto da Figma (`Cmd+V` com `<!--(figma)...(/figma)-->`).
- **Canvas & IR estilo Figma Dev Mode (`src/editor/CanvasViewport.tsx`, `InspectorPanel.tsx`, `LayerTree.tsx`)**
  - Canvas infinito 2D com cursores dedicados (`V` Select, `H`/Espaço Hand Pan, `M`/Alt Redlines de distância em `#FF3366`, `Z` Zoom no cursor), réguas de pixels (`Shift+R`), alças de seleção nítidas, breadcrumb clicável e sincronia bidirecional de hover com a árvore de camadas.
  - O Canvas abre com os mapeamentos ocultos. Para exibir os vínculos do Code Connect sobre o design, clique na porcentagem de cobertura do DS, use o ícone de olho ou pressione `Shift+O`.
  - Inspetor lateral com abas **`Inspect`**, **`Design`**, **`Protótipo`** e **`IR & Audit`**, Box Model visual do Auto Layout, swatches de cores/tokens e snippets adaptados à stack (`CSS`, `TSX` ou `Tailwind`).
- **Multi-Design System em 3 Camadas (`src-tauri/src/design_systems/`)**
  - Separa **1. Design System (Marca/Visual)**, **2. Arquitetura/Spec** (`proprietary-ds`, `material-design`, `shadcn-registry`, `npm-package`, `local-custom`) e **3. Primitivos Headless** (`proprietary`, `material-ui`, `radix-ui`, `base-ui`, `react-aria`, `native`).
  - Os perfis incluídos são Acme Design System, Material Design 3, Cupertino UI e shadcn/ui. O gerenciador permite criar ou clonar perfis, importar `registry.json` e detectar `components.json`.
- **Code Connect Visual Lado a Lado (`src/design-system/CodeConnectView.tsx`)**
  - Comparação visual **Figma (`.fig`) vs. Design System (React / Storybook)** em modo **Lado a Lado** ou **Sobreposição (Onion-Skin)**, diagnóstico claro de pendências/ausências no repositório, auto-descoberta e atalho direto para criar componentes ausentes via Devin (ACP).
- **Storybook Híbrido & Workbench (`src-tauri/src/storybook/`)**
  - Conecta em Storybooks existentes (`index.json`/`stories.json` + iframe) e oferece Workbench embutido escaneando `.tsx` + interfaces `*Props` para repositórios sem Storybook.
- **Design Tokens (W3C DTCG) & Detector de Drift (`src-tauri/src/figma/tokens.rs`)**
  - Exporta **W3C DTCG JSON**, **CSS Custom Properties** e **Tailwind v4 `@theme`**, sinalizando cores hardcoded sem vínculo com tokens.
- **ACP e servidor MCP próprio** (`src-tauri/src/acp/`, `src-tauri/src/mcp_server/`)
  - O cliente conecta o servidor `figmify` por `session/new.mcpServers`. Em Canvas & IR a ponte ao vivo anuncia 24 ferramentas, incluindo `get_implementation_context` paginado, `get_image_asset`, `get_project_skills` e `compose_frame`. Em Code, a ponte tem credencial própria e anuncia 11 ferramentas de leitura. O snapshot de contingência também oferece só leitura.
  - O cliente acompanha streaming, permissões, cancelamento e atividade da execução. A aba de eventos mostra metadados de transporte.

## Como executar

### Pré-requisitos
- Rust estável com `cargo` e `rustc`
- Node.js 22.12+ e `pnpm` (CI com Node.js 24)
- Para o navegador integrado, instale o Google Chrome ou defina `CHROME_PATH` com o caminho absoluto do executável. O aplicativo inclui o pacote `chrome-devtools-mcp` e procura o Node.js no PATH ou nos diretórios usuais do Homebrew.
- Opcional para geração real: `devin-cli` instalado e autenticado (`devin auth login` ou `WINDSURF_API_KEY`)

### Desenvolvimento, Testes e Build

```bash
pnpm install
pnpm tauri:dev

# TypeScript + build de produção do frontend
pnpm build

# Recriar os ícones do aplicativo após editar src/assets/figmify.svg
pnpm icons

# Suíte Rust com arquivos sintéticos
pnpm test:rust

# Inclui os testes que precisam de acesso ao loopback local
cargo test --manifest-path src-tauri/Cargo.toml --lib -- --include-ignored

# Opcional, com Devin CLI autenticado. Abre uma sessão em pasta temporária
# e consulta os inventários locais sem enviar um prompt.
cargo test --manifest-path src-tauri/Cargo.toml --test devin_acp -- --ignored --nocapture

# Testes da conversa, da sessão ACP e do preview (Node.js 22.6+)
pnpm test:agent

# Build desktop nativo
pnpm tauri:build
```

### Testes automatizados

Na raiz do repositório, use Node.js 24, pnpm e Rust estável. Na primeira execução, instale o Chromium usado pelo Playwright. O comando completo é o mesmo do [GitHub Actions](.github/workflows/tests.yml).

```bash
pnpm install --frozen-lockfile
pnpm exec playwright install --only-shell chromium
pnpm test:ci
```

A suíte roda sem Figma Desktop, arquivos privados, credenciais do Devin ou um Storybook já em execução. Os testes de integração usam somente conexões locais. O fluxo do GitHub Actions roda em pull requests, em pushes para `main` e por acionamento manual.

| Comando | Cobertura |
| --- | --- |
| `pnpm check:harness` | Integridade dos `AGENTS.md`, frontmatter das skills em `.agents/skills/` e paridade de comandos IPC entre Rust e frontend |
| `pnpm test` | Testes Node.js do frontend |
| `pnpm test:rust` | Rust e integrações com os arquivos de referência |
| `pnpm test:figma` | Apenas o ciclo de salvar e reabrir, a recuperação de imagens e a importação do HTML da seleção |
| `pnpm test:storybook` | Compilação do Storybook, associação de componentes no Rust e comparação visual no Chromium |
| `pnpm test:studio` | Build do frontend, navegação e protótipos no Chromium em 1100 × 700 e 1440 × 900, com IPC do Tauri simulado |
| `pnpm test:fast-refresh` | Teste opcional com npm, pnpm, registro de pacotes e Chromium. Configura projetos temporários com Vite 8 e 6, edita um componente React e verifica o DOM, a rolagem, a animação e o estado do componente |
| `pnpm test:ci` | Todos os itens acima e testes locais da ponte MCP |
| `pnpm test:browser` | Testes opcionais com Chrome, servidor local temporário e DevTools MCP reais. Verificam navegação, comparação na origem com animações estabilizadas, restauração da página ao cancelar, suspensão de medições instáveis, prévias após edição pelo terminal, limpeza do perfil, recarga lenta e isolamento da referência 1× |

Os [arquivos de referência](src-tauri/tests/fixtures/figma) são sintéticos e ficam no repositório. O arquivo LaranjaPay tem três páginas, 117 camadas e uma imagem. A seleção `.fig` conserva apenas a referência à imagem. O HTML contém os três frames e a imagem incorporada. Os testes gravam cópias em uma pasta temporária e mantêm os originais intactos.

O [Storybook de testes](tests/storybook) roda em `127.0.0.1` com porta dinâmica. O navegador abre as URLs identificadas pelo catálogo do Figmify, verifica os elementos e compara o botão Acme e o cartão de indicadores Banco Laranja com as [imagens aprovadas](tests/storybook/snapshots). Falhas visuais ficam em `test-results/storybook/` e são disponibilizadas por sete dias nos artefatos do fluxo. A referência usa Chromium no macOS com a fonte Inter incluída no projeto.

#### Manutenção das referências

Somente para uma mudança intencional nos exemplos, regenere as referências correspondentes e revise as diferenças antes de versionar. A execução normal nunca atualiza as referências.

```bash
# Recriar arquivos sintéticos com metadados fixos
pnpm fixtures:figma
pnpm test:figma

# Atualizar e conferir capturas do Storybook
pnpm build:storybook
pnpm exec playwright test --config tests/storybook/playwright.config.mjs --update-snapshots
pnpm test:storybook
```

### Análise estática com Semgrep

O workflow [semgrep.yml](.github/workflows/semgrep.yml) roda em pull requests, na `main` e uma vez por semana. Ele tem duas partes:

- **Regras do projeto**, em [.semgrep/project.yml](.semgrep/project.yml). `invoke`, `listen` ou `@tauri-apps/api/window` fora de `src/lib/tauri.ts`, chamadas `reqwest`/`api.figma.com` em `src-tauri/src/figma/` e execução de processos/shell em `src-tauri/src/fast_refresh/` derrubam o CI. `fs::write` e comandos Tauri sem `async` aparecem apenas como aviso, porque já existem no código.
- **Políticas da organização** no Semgrep AppSec Platform, com `semgrep ci`. Essa parte envia os achados e os dados do repositório para o semgrep.dev e exige o secret `SEMGREP_APP_TOKEN` no GitHub. Sem ele, como em pull requests de forks, o passo é pulado com um aviso.

Para rodar na sua máquina, com [uv](https://docs.astral.sh/uv/) instalado:

```bash
pnpm lint:semgrep   # regras do projeto que bloqueiam o CI
pnpm test:semgrep   # casos de teste das regras, em tests/semgrep/
```

### Compatibilidade com arquivos reais do Figma e o Primer React

Com os arquivos nas pastas indicadas abaixo, basta um comando na raiz do projeto.

```bash
pnpm test:compat
```

O comando executa os três testes do Figma e o teste do [Storybook do Primer React](https://primer.github.io/react/storybook/). O Cargo continua após falhas em qualquer grupo e devolve um código de saída diferente de zero se algum teste falhar. Essa execução é opcional e fica fora de `pnpm test:ci` e do GitHub Actions.

| Entrada | Valor padrão |
| --- | --- |
| Projeto original e fonte das imagens | `~/Figmify-Compat-Figma/Travel Website Landing Page (Community).fig` |
| Seleção do mesmo projeto com referências a imagens ausentes | `~/Figmify-Compat-Figma/selecao.fig` |
| HTML nativo da seleção | `~/Figmify-Compat-Figma/selecao.clipboard.html` |
| Código do [Primer React](https://github.com/primer/react/tree/dbfcfef30f410455fb689f9b5d9359fa9f03007e/packages/react) | `~/Figmify-Compat-Storybook/primer-react/packages/react` |
| Storybook publicado | `https://primer.github.io/react/storybook` |

Na tabela, `~` representa a pasta pessoal do usuário. O script reutiliza os arquivos locais sem modificá-los. O teste do Storybook requer internet e consulta a publicação atual, que pode mudar independentemente da cópia local. O Figma pode ficar fechado.

Para repetir os quatro testes durante o desenvolvimento, use `pnpm test:compat:watch`. O [modo de monitoramento do Node.js 24](https://nodejs.org/download/release/latest-v24.x/docs/api/cli.html#--watch-path) funciona no macOS e no Windows. Ele executa a suíte ao iniciar e a repete após mudanças em `src-tauri/src`, `src-tauri/tests` ou `scripts/compat.mjs`. Encerre com `Ctrl+C`.

As variáveis de ambiente abaixo têm prioridade sobre os padrões, inclusive nos comandos individuais. Ao trocar `FIGMIFY_FIG`, esse arquivo também fornece as imagens, a menos que você defina `FIGMIFY_SOURCE_FIG` separadamente.

#### Executar somente a compatibilidade com o Figma

Os [testes de compatibilidade](src-tauri/tests/figma_compat.rs) usam arquivos fornecidos por você. Mantenha-os fora do repositório. Use caminhos absolutos e escolha os casos que correspondem aos arquivos disponíveis.

| Verificação | Entradas necessárias |
| --- | --- |
| `external_fig_round_trip` | `FIGMIFY_FIG` aponta para uma cópia local exportada pelo Figma. |
| `local_fig_image_recovery` | `FIGMIFY_SELECTION_FIG` aponta para uma seleção salva como `.fig` com imagens ausentes. `FIGMIFY_SOURCE_FIG` aponta para o arquivo original que contém essas imagens. |
| `external_clipboard` | `FIGMIFY_CLIPBOARD` aponta para um arquivo com o HTML da seleção copiada no Figma, incluindo o conteúdo de `data-buffer`. |

```bash
# Conferir apenas a reabertura de um arquivo
export FIGMIFY_FIG="/caminho/para/design.fig"
pnpm test:compat:figma external_fig_round_trip

# Conferir os três casos
export FIGMIFY_SELECTION_FIG="/caminho/para/selecao-sem-imagens.fig"
export FIGMIFY_SOURCE_FIG="/caminho/para/origem-com-imagens.fig"
export FIGMIFY_CLIPBOARD="/caminho/para/selecao.clipboard.html"
pnpm test:compat:figma
```

A execução explícita falha com uma mensagem indicando qualquer entrada obrigatória ausente. Os exemplos sintéticos nunca são usados como substitutos. Cada teste lê os arquivos locais e cria os arquivos de saída em uma pasta temporária.

#### Executar somente a compatibilidade com um Storybook externo

Use o projeto React que gerou o Storybook e mantenha o servidor acessível. O teste verifica se o catálogo associa um componente exportado de um arquivo `.tsx` a uma story e se o HTML correspondente contém a raiz do Storybook. A comparação visual automática usa apenas os componentes controlados do projeto.

```bash
export FIGMIFY_REPO="/caminho/para/projeto-react"
export FIGMIFY_STORYBOOK="http://localhost:6006"
pnpm test:compat:storybook
```
