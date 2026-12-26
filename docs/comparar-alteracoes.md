# Comparar alterações de design

1. Abra o projeto, selecione o frame no Canvas e clique em **Marcar baseline** no inspetor quando a implementação corresponder à tela.
2. Depois de editar, clique em **Implementar**. O painel **Comparar alterações** lista inclusões, remoções e propriedades com valores anteriores e atuais. **Cancelar** conserva o marco. **Usar frame completo** mantém o fluxo habitual.
3. Escolha **Usar só alterações** e revise o rascunho em Code antes de enviar. Na hora do envio o backend recalcula o delta para a seleção anexada. A referência visual atual segue o fluxo normal do navegador compartilhado. A conversa não inclui a árvore completa nesse modo.
4. Após conferir a implementação, volte ao Canvas e escolha **Marcar baseline → Atualizar baseline**. A gravação é explícita e independente do histórico do desenho.

O projeto guarda uma cópia bruta da seleção, sem os arquivos de imagem, e os nomes de variáveis, estilos e modos em `.figmify/baselines/`. O limite por seleção é de 64 MiB. Não publique esses arquivos, pois contêm material de design.

Cada documento sem caminho tem um identificador próprio. Duas capturas chamadas `Captura local.fig` mantêm marcos independentes, mesmo quando os frames têm o mesmo ID. Ao salvar o `.fig` pela primeira vez, o Figmify transfere os marcos do projeto aberto para o caminho escolhido e preserva a versão marcada. Se marcar o baseline na origem, entrar em um experimento e salvar o arquivo na pasta original, o marco continuará disponível ao voltar à origem. Os marcos de cada ambiente ficam separados. Se a transferência falhar, o arquivo fica salvo e o Figmify avisa para conferir os marcos. Reabrir o arquivo no mesmo caminho mantém o vínculo. Ao renomear ou mover o arquivo, marque o baseline novamente.

A ponte ao vivo de Code oferece `design_diff` com `docId` e `nodeId`. A leitura retorna `null` sem baseline. A comparação por ID devolve `added`, `removed` e `changed`, com caminho legível e mudanças por campo, inclusive `parent` e `order`. A ferramenta não recebe caminhos de arquivo e não pode substituir um marco. Ao comparar, os dois lados resolvem nomes nas suas próprias tabelas, mantendo medidas e estilos diretos do desenho.
