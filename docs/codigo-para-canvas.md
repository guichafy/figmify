# Da prévia local ao Canvas

Em **Code → Navegador**, abra o app local, escolha o tamanho e posicione a página. Clique na câmera **Capturar tela para o Canvas**. A ação também funciona sem compartilhar o Chrome com um agente. O Studio abre **Captura local.fig**, um documento novo em memória, e seleciona o frame importado. Salve quando quiser. **Desfazer** volta ao frame inicial vazio. **Refazer** recupera também as variáveis.

A captura mede a parte visível da rota atual no Chrome. Preserva caixas, texto editável, cores, contornos uniformes, raio e opacidade. Converte contêineres Flexbox inteiros em Auto Layout. Em contêineres cortados pela janela ou com rolagem interna, mantém as posições medidas para que os itens visíveis fiquem no mesmo lugar. Nos demais layouts, também usa as medidas atuais. Traçados de SVG inline são aproximados por segmentos editáveis. A coleção **CSS local** recebe até 128 variáveis de cor do elemento raiz nos modos Light e Dark. O Chrome alterna a classe `dark` apenas durante a medição e restaura a classe original. Cores com correspondência única ficam vinculadas. A captura importa até 128 camadas e sinaliza cortes.

Imagens externas, vídeos, pseudo-elementos, iframes, conteúdo de campos de formulário e scripts não são importados. Texto visível pode conter informações particulares. Confira o documento antes de compartilhá-lo. Fontes, quebras de linha, transformações, envolvimento de itens e caminhos vetoriais complexos podem exigir ajustes.

## Sincronização incremental pelo MCP

Durante um pedido no chat de Design, use `list_frames` ou `create_document` para obter `docId` e o `parentId` de uma página. As quatro ferramentas abaixo exigem um turno de Design ativo na ponte local.

| Ferramenta | Como usar |
| --- | --- |
| `conversion_status` | Com `docId`, lista chaves, páginas, nós, caminhos, hashes e os indicadores `sourceMissing` e `orphan`. |
| `upsert_variables` | Use `key` no formato `tokens:src/theme.css` e `updates` com `collectionName`, `variableName`, `valueType` e `modeValues` por nome de modo. Cores em hexadecimal. |
| `upsert_component` | Use `src/Buy.tsx#Buy` como chave e os campos de `compose_frame`. Cria um componente mestre e preenche uma sugestão de Code Connect no perfil ativo se ainda não houver vínculo. |
| `upsert_screen` | Use uma chave como `route:/checkout` sem parâmetros, mais os campos de `compose_frame`. |

Nos três comandos de atualização, forneça também `sourcePath` relativo a um arquivo regular do projeto e `sourceHash` calculado pelo chamador. Repetir a chave, o caminho e o hash mantém a versão existente. Um hash novo substitui o conteúdo importado, preserva a posição e a identidade da raiz e respeita vínculos anteriores. Desfaça pelo histórico do documento. Os registros seguem a página nos metadados locais do arquivo salvo. Verifique ou edite o vínculo em **Code Connect** e salve explicitamente o perfil para gravá-lo em `.figmify/design-systems.json`. O MCP de Design não grava arquivos no repositório.
