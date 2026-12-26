# Inspeção e diagnósticos do Chrome

Em **Code → Navegador**, compartilhe a aba com um agente local e clique em **Inspecionar e corrigir**. Aponte para um elemento e clique na imagem. **Subir ao pai** atravessa também as fronteiras de Shadow DOM aberto (`>>>`) e iframe de mesma origem (`>>iframe>>`). O destaque é desenhado pelo Studio. A página não recebe o clique.

**Congelar** pausa animações em execução e bloqueia a rolagem durante a escolha. O ponteiro da página continua no último ponto de interação. Use **Retomar**, **Esc** ou saia do seletor para liberar a página. A proteção do Chrome também libera as animações após um minuto. Animações que já estavam pausadas continuam assim. Vídeos e temporizadores JavaScript podem continuar.

**Copiar contexto para o agente** copia a abertura da tag, o seletor e, quando o React fornece dados de desenvolvimento, o componente e a origem com linha e coluna. **Enviar para o chat** prepara um pedido editável com estilos e medidas. Valores de controles de formulário ficam de fora. Revise textos visíveis e classes antes de enviar.

O contador de diagnósticos abre os últimos 40 eventos da aba. O Studio guarda apenas categorias conhecidas e posições numéricas. Descarta mensagens livres, argumentos, endereços externos e o conteúdo do overlay de compilação do Vite. Uma nova navegação de documento limpa a lista. Clique em **Enviar erros ao agente** para solicitar a correção no chat de Code em um clique. O pedido inclui até 12 registros, preserva seu rascunho e deixa de fora a seleção do Canvas. **Resumir novos erros após edições no chat** acrescenta até seis diagnósticos novos ao retorno de cada turno de Code com a aba compartilhada, inclusive após Fast Refresh. A opção vale para a aba atual.
