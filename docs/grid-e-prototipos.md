# Grade e controles de protótipo

## Organizar um frame

No inspetor de **Design**, ative **Auto Layout** e escolha **Grid**. Em **Colunas**, experimente `80px 1fr 2fr`. A primeira coluna mede 80 pixels. As outras dividem o espaço disponível na proporção de um para dois, descontados os intervalos e o preenchimento. Use `hug 60px` em **Linhas** para ajustar a primeira ao conteúdo e dar altura fixa à segunda. Separe as medidas por espaços e confirme com Enter ou saindo do campo.

Ajuste **Entre colunas** e **Entre linhas** independentemente. Selecione uma camada filha em **Fluxo** para escolher a coluna e a linha iniciais e quantas células ocupar. Em **Automática**, o Taffy escolhe a posição livre. **Livre** retira a camada do fluxo. O inspetor aceita até 128 trilhas por eixo e extensões de 1 a 128. Uma trilha proporcional precisa de um valor positivo.

O backend calcula as caixas que DOM/SVG e Skia desenham. O arquivo usa o modo nativo `GRID`, mapas de posição e dimensionamento, intervalos, âncoras e extensões. Redimensionar a trilha mantém a identidade das células vinculadas. Em esquemas antigos sem suporte nativo, o Figmify guarda os dados nos metadados do plugin. A edição cobre medidas fixas, proporcionais e ajuste ao conteúdo. O inspetor não edita separadamente limites mínimos e máximos de uma mesma trilha.

## Usar a biblioteca durante a reprodução

1. Insira uma instância da **Biblioteca.ds.fig** de um projeto shadcn Radix UI ou Base UI.
2. Selecione a instância, abra **Protótipo** e marque **Controle interativo**. A marca é uma propriedade da camada e participa do histórico e do salvamento.
3. Clique em **Reproduzir**. Use Tab e Shift+Tab para mover o foco. Espaço alterna Switch e Checkbox. Input e Textarea aceitam edição. Select permite selecionar pelo teclado. Em Tabs, use as setas, Home e End. Uma instância com chave `shadcn:slider` também aceita as setas.
4. **Reiniciar**, trocar o fluxo ou fechar o reprodutor descarta os valores. O arquivo conserva apenas a escolha de ativar o controle.

Ao salvar e reabrir um arquivo, cada instância aninhada mantém suas próprias configurações de grade e de **Controle interativo**. Ao editar o componente de origem, as instâncias acompanham as propriedades herdadas e preservam os ajustes locais. Por exemplo, mudar a quantidade de linhas de uma célula na instância ainda permite que a quantidade de colunas acompanhe o componente.

O reprodutor reconhece as chaves da biblioteca e usa elementos HTML locais com semântica de teclado. Respeita o estado inicial e as variantes desabilitadas. Os componentes de código do repositório não são carregados. Em Select, personalize o texto da instância usando `Cidade | Recife | Curitiba`. Sem opções explícitas, o protótipo oferece três opções de exemplo.

## Executar ações importadas

Abra um arquivo com ligações de variáveis e reproduza a tela. **Definir variável** aceita números, texto, booleanos e cores. **Trocar modo de variável** escolhe um modo da coleção. **Ação condicional** avalia os ramos em ordem e executa o primeiro verdadeiro ou o último sem condição. A sequência pode, por exemplo, somar um a um contador e navegar quando ele alcançar três. A troca de variante pode aparecer sozinha, em uma sequência ou no ramo de uma condição. Valores, modos e variantes são locais a cada reprodução.

O reprodutor interpreta os dados Kiwi das ligações. Aceita referências e aliases, aritmética, comparação, lógica, conversão de texto e expressão ternária. Atualiza vínculos de texto, visibilidade, opacidade, dimensões, raio, preenchimentos e traços em uma cópia da tela. O cálculo de variáveis durante a reprodução não refaz o Auto Layout. O painel identifica as ações importadas e permite removê-las. A criação de expressões no inspetor está fora deste marco.

O interpretador limita uma interação a 512 etapas, 128 ações por lista, 16 níveis de condicionais e 24 de expressões ou aliases. Um alvo inexistente, operação desconhecida, divisão por zero ou condição inválida cancela a sequência sem aplicar resultados parciais. Nenhum código do arquivo é executado. A interação Kiwi original permanece em `source` e volta ao arquivo ao salvar.

A [RFC de colaboração local](colaboracao-p2p.md) descreve o estudo de uma sessão entre pares. Nenhum serviço de rede foi habilitado para essa proposta.
