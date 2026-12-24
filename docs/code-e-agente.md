# Code, navegador e agente (ACP/MCP)

Referência detalhada da integração entre **Canvas & IR** e **Code**, navegador Chrome compartilhado, Fast Refresh, comparação visual 1×, skills locais, inspeção de sessão ACP e permissões do Devin.

## Do pedido à tela

O projeto abre em **Canvas & IR**. O painel da direita reúne **Chat**, **Design**, **Protótipo**, **Inspect** e **IR & Audit**. Para experimentar sem credenciais, ative **Usar simulador local** nas configurações e crie um projeto com **Usar template → Acme Design System → Acme Checkout**.

1. Em **Chat**, peça “Crie uma tela de login” ou selecione uma camada e descreva o ajuste. O agente edita o Canvas local pela ponte MCP. A criação com `compose_frame` insere até 128 camadas em uma transação. Confira o resultado e use desfazer ou refazer no Canvas. **Copiar p/ Figma** copia a seleção e **Salvar .fig** grava o documento local. A integração não publica no Figma online.
2. Clique em **Implementar** para preparar um pedido em **Code** com a seleção atual. Revise antes de enviar. Também é possível iniciar pelo inspetor, Code Connect, Storybook ou Tokens. Clique na linha de camadas e tokens para inspecionar o contexto. Desmarcar **Anexar** omite a seleção do pedido. O MCP do Figmify continua disponível se habilitado.
3. Cada área tem rascunho, histórico, permissões e sessão ACP próprios. A seleção e o Design System são comuns às duas áreas. Um pedido pode ser executado por vez. Quando houver uma permissão pendente, clique na área sinalizada no menu. **Enter** envia o pedido e **Shift+Enter** quebra a linha.

## Implementar e conferir em Code

- **Arquivos** abre a árvore do repositório selecionado em modo de leitura. Escolha um arquivo e use **Pedir ao agente** para preparar uma mensagem com o caminho relativo. Atualize a árvore após alterações externas. O leitor aceita texto UTF-8 até 1 MiB e 20 mil linhas. Exibe até mil entradas por pasta e omite caminhos ocultos, links simbólicos e pastas de dependências e build.
- **Code Connect** vincula componentes, imports, variantes, props e slots do Design System. As notas de uso ficam disponíveis ao agente. A IR e o MCP resolvem a mesma instância, priorizando valor fixo, override, variante e valor padrão, nessa ordem. O agente recebe os vínculos da seleção e instruções para verificar os imports e as APIs no repositório. Salvar e remover vínculos atualiza o perfil do projeto. **Exportar JSON** também grava uma cópia do perfil ativo em `figmify.connect.json`.
- **Figma e prévias** reúne a referência do Figma, as prévias/versões do agente (incluindo os detalhes da medição automática) e os blocos de código. O agente pode editar o repositório sem incluir blocos na resposta. Sem uma aba compartilhada, para implementações com seleção o agente recebe um caminho exclusivo em `.figmify/preview-<id>.png` para uma captura a 1× (até 8 MiB e 32 megapixels). Se não puder capturar, pode retornar uma aproximação HTML estática e isolada. A lista de versões é temporária e separada por seleção. As capturas gravadas no repositório permanecem no disco.
- **Navegador** mostra o site em execução. Quando o repositório declara um servidor Node/JS em `package.json` (Vite, Next.js, Astro, React Router, Remix, Nuxt, SvelteKit, Angular, Create React App, Rsbuild, Parcel, Webpack ou scripts `dev`/`start`/`serve`, inclusive em workspaces), a barra superior de **Code** e o estado inicial do **Navegador** exibem controles para iniciar, reiniciar e parar o servidor local. Também é possível iniciar externamente e abrir uma URL local com porta, como `http://localhost:5173/checkout`. São aceitos `localhost`, `127.0.0.1` e `[::1]`. As portas do app (1420) e de depuração são reservadas. O limite de 8.192 bytes vale para a URL completa, incluindo os parâmetros e o fragmento após `#`, tanto ao abrir o site quanto ao capturar a imagem. A página pode carregar scripts e outros recursos externos. Use um projeto de confiança.

### Servidor de desenvolvimento local em Code

Ao entrar em **Code**, o Figmify lê estaticamente `package.json`, lockfiles (`pnpm`, `npm`, `yarn` ou `bun`) e workspaces do repositório selecionado. Quando identifica um ou mais scripts de servidor web, exibe na barra superior de **Code** um controle compacto estilo VS Code (com seletor de script quando há múltiplas opções).

- **Confirmação na primeira execução:** iniciar um servidor executa o script configurado no `package.json`. Antes da primeira execução, o app exibe a pasta, o comando exato do gerenciador e o conteúdo do script para confirmação. A aprovação é salva localmente por hash SHA-256 em `dev.figmify.app/dev-server-trust-v1.json` (sem gravar caminhos nem scripts em texto puro) e é revogada automaticamente se o script do projeto mudar.
- **Integração com o Navegador e com o agente:** quando o servidor informa a URL local (normalizando `0.0.0.0` e `[::]` para `localhost`), o campo do **Navegador** é preenchido automaticamente com atalho **Abrir no Navegador**, preservando a escolha de compartilhamento e a sessão ACP de Code. Parar ou reiniciar o servidor mantém o Chrome aberto e funciona mesmo durante uma execução do agente. Enquanto o servidor estiver ativo, o pedido de Code informa a URL ao agente para evitar servidores duplicados no terminal.
- **Saída e ciclo de vida:** o botão de terminal abre o painel recolhível **Saída do servidor** (limitado às últimas 300 linhas, sem códigos ANSI e com redação de credenciais). Falhas de inicialização abrem o painel automaticamente. Trocar Design System ou configurações do ACP mantém o servidor rodando; trocar de projeto, trocar de repositório ou fechar o Figmify encerra todo o grupo de processos para não deixar portas ocupadas.

### Navegador Chrome compartilhado e recuperação de capturas

O navegador controla uma aba do Chrome com perfil temporário. Clique na página para interagir, use **Esc** para voltar ao endereço e escolha o tamanho da janela no seletor. A opção **Seleção** usa as medidas do Figma quando cabem em 3840 × 2160 px. **Comparar com Figma** obtém um PNG da aba e ativa o **Modo comparação** na própria aba **Navegador**, mantendo a sobreposição com o Figma, controle de opacidade, zoom, modo **Diferença**, detalhes por camada, atualização da captura e saída para voltar à navegação interativa. Use **Diferença** em 100% para verificar a sobreposição. Áreas pretas representam pixels iguais no tamanho exibido. Confira avisos de redimensionamento, fontes e imagens. Também é possível importar PNG ou JPEG para visualização em **Figma e prévias**.

Ao abrir a prévia, o Figmify espera o Chrome ativar a página antes de consultar o histórico. Se houver um redirecionamento local, ele usa o endereço de destino. Essa espera não recarrega a página nem consome as tentativas de recuperação da imagem.

Quando o Chrome confirma uma navegação ou mudança de rota durante uma captura, o Figmify descarta a imagem anterior e pede uma nova. O mesmo vale para a comparação com o Figma e para o salvamento da prévia. Essa troca não repete cliques ou recargas e não consome as tentativas de recuperação. O Chrome decide a posição de rolagem após uma recarga. Cada comparação restaura a posição que encontrou na página ao iniciar a medição.

Se o Chrome falhar ao enviar a imagem, o navegador mantém a última prévia visível e tenta atualizá-la mais três vezes, com intervalos de 0,5 s, 1 s e 2 s. Quando a janela ou a aba do navegador está oculta, as tentativas ficam em pausa. Se a falha persistir, cada clique em **Tentar novamente** solicita uma imagem. Assim que uma nova imagem chega, a atualização contínua é retomada. A recuperação preserva a página aberta, a rolagem e a sessão do agente.

**Compartilhar com o agente de Code** vem marcado para agentes locais. Desmarque antes de abrir se quiser manter o site fora da sessão. O [Chrome DevTools MCP](https://github.com/ChromeDevTools/chrome-devtools-mcp) pode ler e controlar a página, inclusive console e rede. Evite credenciais e outros dados sensíveis. O simulador e o modo `--cloud` não recebem esse servidor.

Com o Chrome compartilhado, o Figmify verifica localmente os arquivos da implementação no início e no fim de cada pedido em **Code**. Rolagem, animações, redimensionamento e mudanças de conteúdo na aba, por si só, não criam uma prévia. Se os arquivos voltarem ao estado inicial, o app também descarta a captura, mesmo que o ACP tenha registrado uma edição.

Quando há uma mudança nos arquivos, o app salva a captura final em `.figmify/preview-<id>.png` e mostra o caminho no chat se o ACP registrou uma edição ou se a imagem mudou. Assim, uma edição pelo terminal pode gerar uma prévia mesmo sem registro no ACP e sem uma seleção no Figma. O PNG salvo preserva a posição e o instante da aba no fim do pedido. A medição com o Figma é independente e pode aparecer no chat mesmo quando nenhuma prévia é salva.

A verificação compara os caminhos e o conteúdo de arquivos de código, estilos, dados e recursos web. Ela ignora links simbólicos, pastas ocultas como `.figmify`, dependências em `node_modules` e saídas como `dist`, `build` e `coverage`. Apenas o resumo local é mantido durante o pedido. Se a leitura falhar ou exceder 50 mil entradas ou 256 MiB de arquivos verificados, o chat avisa e o app pula o salvamento automático. Pedidos cancelados e páginas abertas sem compartilhar também ficam de fora. Se o PNG passar de 8 MiB, a prévia fica apenas no histórico da sessão.

O ACP negocia servidores ao iniciar a sessão. Abrir ou fechar uma página compartilhada encerra a sessão de Code. O chat permanece visível, mas o agente se reconecta no próximo pedido sem o histórico anterior. A sessão do Canvas continua aberta. **Inspecionar e corrigir** prepara um pedido para conferir a página atual, ajustar os arquivos e validar o resultado na mesma aba. Revise e envie. A indicação de MCP enviado à sessão confirma a configuração enviada ao agente. Confira na conversa quais ferramentas ele realmente usou.

## React com Vite e Fast Refresh

Ao entrar em **Code** e depois de um pedido, o Figmify lê o `package.json` e a configuração do Vite na raiz do repositório. A análise é local e não executa o projeto. Se faltar o plugin, **Arquivos** e **Navegador** oferecem **Configurar Fast Refresh**. Você pode dispensar o aviso até voltar a Code.

1. Abra **Configurar Fast Refresh** e confira a pasta, os arquivos e o comando. Use a instalação em projetos de confiança. **Cancelar** mantém os arquivos intactos.
2. **Aplicar configuração** reutiliza o plugin React ou SWC declarado. Quando é preciso instalar `@vitejs/plugin-react`, o app identifica npm ou pnpm, usa npm se não houver indicação e desativa os scripts de instalação. O gerenciador pode acessar o registro e atualizar `package.json`, o arquivo de dependências travadas e `node_modules`. Se a instalação falhar, confira as dependências antes de tentar novamente.
3. O app cria `vite.config.mjs` ou acrescenta o plugin a uma configuração ESM estática existente, preservando os outros plugins e opções. Em configurações dinâmicas, HMR desativado ou gerenciadores conflitantes, siga o aviso para revisar o projeto. Se a configuração mudar após a análise, verifique novamente antes de aplicar.

Se o servidor já estiver aberto, o Vite pode recarregar uma vez ou exigir um reinício para reconhecer o plugin. Quando o servidor estiver sendo gerenciado pelo Figmify, o banner de sucesso oferece o botão **Reiniciar servidor** diretamente. Em edições compatíveis de componentes React, o Fast Refresh ajuda a manter a rolagem, as animações e o estado. Alterações que remontam componentes ou exigem uma recarga ainda podem reiniciar esse estado.

## Comparação automática em Code

1. Selecione uma tela no **Canvas & IR**, clique em **Implementar** e abra **Code → Navegador**. Com uma seleção visível de até 3840 × 2160 px, a página abre por padrão no tamanho da seleção. Para recuperar esse tamanho, use o botão **Usar** com as dimensões do frame.
2. Abra o servidor local com o compartilhamento marcado, mantenha a seleção anexada e ative o MCP do Figmify. Confira se a página corresponde à seleção. A medição volta ao início da página automaticamente. Em **Inspecionar e corrigir**, revise e envie o pedido. As permissões do agente continuam valendo. Em **Manual**, confirme cada operação que o agente solicitar.
3. O Figmify mede a página antes de enviar o pedido. O Devin recebe as áreas divergentes, a geometria, os estilos renderizados pelo Canvas e amostras de cor. Após editar o projeto, ele é orientado a esperar a atualização e conferir a mudança na mesma aba com o Chrome DevTools MCP antes de chamar `compare_preview_to_figma` com `{}`. Se não conseguir confirmar a atualização, deve suspender os ajustes e pedir autorização no chat antes de recarregar. A orientação é tentar até três rodadas, parar sem progresso ou ao atingir até 0,2% sem problemas relevantes. A ferramenta aceita até seis consultas por pedido.
4. Ao final, o Figmify repete a medição. Confira a variação no chat. Para ver as camadas de uma versão salva, abra **Figma e prévias → Preview** e expanda **Diferença visual**. O contador de consultas MCP distingue as chamadas ao comparador feitas pelo agente das duas medições automáticas. Sem o MCP ao vivo do Figmify, o agente não consegue pedir medidas intermediárias.

**Comparar com Figma** também mede manualmente, inclusive sem compartilhar com o agente. A referência é o Canvas DOM/SVG da seleção local na hora do pedido. O app renderiza essa referência em um Chrome temporário separado, sem scripts do documento nem acesso à rede. A página de implementação não recebe o desenho. O relatório compara PNGs na escala 1×, compondo transparência sobre branco. Cada pixel com diferença maior que 16 em algum canal RGB entra uma vez no total. As regiões podem se sobrepor e a lista é limitada às 12 mais divergentes entre as camadas analisadas. A sobreposição usa a mesma imagem de referência do relatório.

**Comparar com Figma** e o chat de Code reutilizam a última imagem de referência do Canvas em memória. Comparar outro documento, outra camada, novas dimensões ou conteúdo visual diferente, inclusive uma imagem substituída, gera uma nova referência. Trocar de projeto ou repositório e fechar o documento de referência também libera essa imagem. Cada comparação captura o site novamente. As medições e o limite de consultas MCP são independentes por pedido.

Todas as medições 1×, inclusive as de `compare_preview_to_figma`, usam a origem da página e dos painéis roláveis. O Figmify oculta as barras de rolagem durante a leitura e estabiliza os efeitos CSS e Web Animations. Para ciclos contínuos, usa o estilo base. Para animações finitas que mantêm o último quadro, usa o estado final. Depois, restaura a rolagem e os efeitos da aba. No modo comparação do **Navegador**, a sobreposição usa os pixels medidos. Em **Figma e prévias → Preview**, você vê a captura original salva da versão.

Se duas capturas com intervalo de pelo menos 100 ms ainda diferirem, o Figmify suspende aquela medição. O Devin recebe um aviso para evitar ajustes baseados no movimento. A prévia continua disponível. Tente medir novamente quando a página se estabilizar. Mudanças lentas ou intermitentes, como um relógio que atualiza a cada segundo, podem escapar desse intervalo. Fontes ausentes e dados diferentes ainda podem influenciar o resultado.

Tamanhos diferentes permitem uma sobreposição manual sem pontuação. Verifique separadamente acessibilidade, comportamento e responsividade.

## Skills e revisão

O Figmify mantém verificações locais por repositório e Design System. Ao concluir uma execução real com seleção anexada, atividade de ferramentas ou escrita de arquivos e sem falhas de ferramentas reportadas, registra os sinais da auditoria da seleção. Sinais recorrentes reforçam verificações de mapeamentos, cores, tokens e layout em pedidos futuros. Isso mede recorrência e não certifica a qualidade do código.

No modo comparação do **Navegador**, registrar **Layout**, **Tipografia** ou **Cor** salva uma preferência de revisão imediata e prepara uma correção no chat. A aba **Skills** permite inspecionar a origem, desativar ou excluir cada regra. Regras excluídas podem ser aprendidas novamente. O histórico guarda contagens, preferências e datas na pasta de dados locais do aplicativo em `dev.figmify.app/skills-v1`. As instruções vêm de um catálogo controlado. O histórico de skills não armazena código, prompts ou imagens.

## Inspecionar a sessão do Devin

No chat de **Canvas & IR** ou de **Code**, selecione o repositório e clique na faixa **Sessão ACP** abaixo da barra do agente. Use **Conectar agente** para consultar a sessão sem enviar um pedido. Depois de conectar, a faixa mostra o modelo informado pelo agente e, quando disponível, a porcentagem de contexto ocupada.

- **Opções da sessão** mostra a configuração atual e as alternativas que o agente anunciou. Expanda **Modelo** para buscar por nome ou ID. Modo do agente, raciocínio, velocidade e outras opções dependem da versão, da conta e do agente. O modo do agente é independente da escolha entre **Canvas & IR** e **Code**.
- **Janela de contexto** mostra uso e capacidade em tokens quando o ACP envia `usage_update`. Se houver apenas uma opção de tamanho, o painel mostra esse valor. Sem esses dados, o tamanho fica indisponível. Os tokens de entrada e saída da resposta aparecem separadamente na conversa, junto do modelo selecionado ao enviar e das skills do Figmify que entraram no pedido.
- **Recursos da sessão** reúne os comandos, skills por comando, plugins ativos e capacidades anunciadas. **Devin CLI local** consulta `devin skills list --json` e `devin mcp list --json` no diretório da sessão. Use **Atualizar** após mudar a configuração local. Uma skill listada pode nunca ter sido invocada. Um MCP habilitado pode estar indisponível. A consulta local fica desativada no Cloud, no simulador e em outros agentes.
- **Figmify** mostra as ferramentas oferecidas pelo MCP integrado e as verificações habilitadas no projeto. Gerencie essas verificações em **Skills**. O painel omite argumentos de servidores, URLs, variáveis de ambiente e credenciais do inventário.
- **Conexão** distingue o modelo solicitado do modelo confirmado pela sessão. Em **Configurar**, o campo **Modelo solicitado** sugere IDs anunciados pela conexão atual. Alterar a configuração do agente encerra as duas sessões e fecha o navegador do projeto, com a exceção abaixo. No Devin Cloud, as opções locais de modelo e tipo de agente são ignoradas.

## Permissões do Devin local

Em **Configurar agente → Modo de permissão do Devin**, escolha como o agente pode agir em Canvas e Code. A escolha vale enquanto o Figmify estiver aberto. Alterar apenas o modo preserva a página do Chrome e as mensagens visíveis. Os dois agentes recebem sessões novas no próximo pedido, sem o contexto anterior. O app mantém as configurações globais do Devin intactas.

| Modo | Comportamento |
| --- | --- |
| **Manual** (padrão) | Você aprova cada gravação de arquivo solicitada ao Figmify via ACP e decide os demais pedidos de permissão que o Devin encaminhar. |
| **Edit** | O Devin pode gravar arquivos no projeto sem confirmação do Figmify. As demais ações seguem as regras de permissão do agente. |
| **Smart** | O Devin libera edições no projeto e avalia outras ações antes de executá-las. Pode pedir confirmação. |
| **Bypass** | Com confirmação explícita ao salvar, permite ao agente executar comandos e ferramentas sem pedir aprovação individual. Ao trocar de repositório, volta para Manual. A geração de templates em uma pasta temporária também usa Manual nesse caso. |

O [Devin aplica as regras da organização](https://docs.devin.ai/cli/reference/permissions) em todos os modos. O seletor é exclusivo do Devin local com ACP, fora do simulador, Cloud e sandbox. O app confere o modo anunciado ao conectar e antes de enviar. Manual e Edit usam o modo de edição `accept-edits` anunciado como Code pelo ACP. Em Manual, o Figmify também intercepta `fs/write_text_file` antes de gravar. Essa proteção cobre as gravações delegadas ao app pelo ACP. Comandos de shell e ferramentas externas têm suas próprias permissões. O cartão de permissão mostra um resumo dos argumentos quando disponíveis.

Se o resumo cortar um comando do terminal, abra **Ver comando completo**. Para revisar o código de `evaluate_script` do Chrome DevTools MCP, abra **Ver função JavaScript completa**. Expandir ou recolher o texto mantém o pedido pendente. **Permitir uma vez** vale apenas para aquele pedido. O Figmify oculta comandos e funções em que detecta credenciais e avisa quando o texto excede 256 KiB.

## Conexão ACP, servidor MCP e limites

O cliente ACP (`src-tauri/src/acp/`) conecta o servidor `figmify` (`src-tauri/src/mcp_server/`) via `session/new.mcpServers` e acompanha streaming, permissões, cancelamento e atividade da execução (a aba de eventos mostra metadados de transporte). Em **Canvas & IR**, a ponte ao vivo anuncia 24 ferramentas, incluindo `get_implementation_context` paginado, `get_image_asset`, `get_project_skills` e `compose_frame`. Em **Code**, a ponte tem credencial própria e anuncia 11 ferramentas de leitura. O snapshot de contingência também oferece só leitura.

O padrão é `devin acp`. As configurações aceitam outro executável e argumentos compatíveis com ACP v1 via stdio. O simulador oferece modelos editáveis de exemplo e uma prévia HTML/TSX limitada a 128 camadas, com suporte parcial a imagens e efeitos. Não executa inferência nem alimenta o aprendizado automático.

A ponte ao vivo só permite edição durante uma execução de design. Os callbacks ACP de escrita são bloqueados nesse modo. Em código, os callbacks ficam restritos ao repositório e o MCP do Figmify permite apenas leitura. Essas restrições não isolam o processo do agente nem ferramentas externas que ele controla. Revise as permissões do CLI e do repositório. O parser funciona offline, mas um agente conectado pode enviar o contexto ao provedor.
