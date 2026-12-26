# Pontos de restauração, worktrees e prévias em Code

## Voltar ao estado anterior a um pedido

Em uma pasta com `.git` na raiz, o Figmify cria um ponto de restauração antes de enviar cada pedido de Code ao agente. O estado inicial inclui alterações locais ainda sem commit e arquivos novos. Ao fim do pedido, o chat indica quais arquivos foram criados, alterados ou excluídos. Abra a lista para revisar os caminhos. Um pedido cancelado ou interrompido também pode ter alterado arquivos.

Clique em **Restaurar ponto anterior**, confira o resumo e confirme. A restauração repõe o conteúdo anterior, recria arquivos excluídos e remove os criados naquele turno. Outros arquivos ficam intactos. Se um dos arquivos do pedido tiver mudado depois, a operação será bloqueada antes de gravar. Resolva as alterações mais recentes primeiro. Evite editar os mesmos arquivos durante um pedido, pois a diferença inclui todas as gravações feitas no disco nesse intervalo.

Os 30 pontos mais recentes de cada pasta ficam nos dados locais do Figmify em `dev.figmify.app/checkpoints-v1`. O chat pode mostrar um ponto que já expirou. Os registros contêm caminhos relativos, hashes, permissões em sistemas Unix e o conteúdo anterior dos arquivos alterados ou removidos. O recurso não usa comandos Git, não muda o índice, o HEAD ou o stash e não envia cópias para um serviço externo. O histórico do Canvas é independente.

## Experimentar uma mudança em outra pasta

1. Abra **Code → Arquivos** ou **Code → Navegador** e clique em **Experimentar em worktree isolado**. Confira os limites abaixo e confirme. O Git deve estar instalado.
2. Aguarde o indicador **Worktree isolado**. A troca encerra as sessões ACP, o Chrome integrado e o servidor gerenciado da pasta anterior. O agente e os comandos de projeto passam a usar a cópia, com o perfil de Design System salvo no projeto. Use **Rodar projeto** para preparar as dependências e iniciar o servidor ali, com as aprovações habituais.
3. Teste as mudanças. Se fechar o projeto, abra a pasta original e escolha **Retomar experimento** para voltar à mesma cópia. A opção **Descartar worktree** ao lado também permite excluir a cópia sem reabri-la, mesmo quando um perfil inválido impede a retomada. A sessão e o servidor da pasta original continuam ativos.
4. Para concluir, escolha **Aplicar no projeto original** ou **Descartar worktree**. Revise os caminhos e confirme. Se a diferença mudar durante a revisão, refaça a conferência. Ao aplicar, uma edição concorrente no mesmo arquivo da pasta original bloqueia a gravação. O Figmify aplica a diferença nos arquivos locais, sem criar commit ou fazer stage. Ao descartar, a pasta original fica intacta. Ambas as ações removem o worktree e os pontos de restauração dele.

O Figmify mantém um worktree Git destacado por projeto em `dev.figmify.app/experiments-v1`. Um repositório privado e um índice próprio guardam o estado inicial da cópia. O histórico e os remotos da pasta original ficam de fora. O Figmify executa os comandos de preparação nesse diretório privado, com ambiente restrito, configuração global e de sistema desativada, sem modelos, hooks ou filtros do projeto. Os arquivos são materializados após a última chamada ao Git. O isolamento separa as árvores de arquivos. Agentes, scripts e servidores iniciados com sua autorização continuam sendo programas locais.

Se a revisão falhar, o Figmify bloqueia **Aplicar no projeto original**. Corrija o problema indicado e tente de novo. Para abandonar a cópia mesmo assim, escolha **Descartar worktree** e confirme **Descartar sem revisão**. Essa ação exclui definitivamente as alterações da cópia. O Figmify verifica a identidade do worktree antes de removê-lo.

### Quais arquivos entram

Ambos os recursos consideram arquivos regulares com caminhos UTF-8 válidos, inclusive os ainda sem rastreamento. O Figmify não interpreta regras de `.gitignore`. Pastas ocultas, links simbólicos, dependências em `node_modules`, saídas comuns de compilação e testes, arquivos `.fig`, arquivos de ambiente e nomes comuns de chaves e credenciais ficam de fora. Entre os arquivos ocultos, apenas `.gitignore`, `.gitattributes`, `.editorconfig`, `.prettierrc` e `.eslintrc` entram. Arquivos excluídos desse escopo que forem criados no experimento serão perdidos ao encerrá-lo, inclusive ao aplicar.

O worktree inclui também `.figmify/design-systems.json` após validar a configuração e o perfil ativo. Alterações nesse arquivo aparecem na revisão. Se ele também tiver mudado na origem, a aplicação inteira será bloqueada. Descartar mantém os perfis da origem. Os demais arquivos de `.figmify/` ficam de fora, e os pontos de restauração por pedido continuam sem incluir essa pasta.

O limite por leitura é de 50 mil entradas e 256 MiB de conteúdo elegível. Se a cópia inicial falhar, o pedido de Code ou a criação do worktree é interrompido. Se a leitura final falhar, o chat avisa que o ponto ficou indisponível. Confira o projeto antes de continuar.

## Conferir três larguras lado a lado

No **Navegador**, abra a rota local e clique em **Prévias lado a lado**. As prévias de celular, tablet e desktop começam com 390, 768 e 1440 px de largura. Ajuste as larguras de 240 a 1920 px e clique em **Aplicar**. A grade acompanha a URL local da aba principal e atualiza as imagens enquanto está visível.

Cada coluna usa um perfil temporário independente do Chrome. Sessão de login, rolagem e estado de interação podem diferir da aba principal. Clique em **Tela única** para interagir, inspecionar, capturar para o Canvas ou comparar com a seleção do Figma em 1×. A grade mantém as dimensões e a rolagem da aba compartilhada.
