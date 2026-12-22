# Protótipos interativos, fase 3: Smart Animate, variáveis e condições

- **Data:** 21/12/2026
- **Situação:** proposta, aguardando aprovação. Nada deste documento foi implementado.
- **Depende de:** fase 1, já implementada, e [fase 2](2026-12-21-prototipo-fase-2-design.md), para overlays, gatilhos e componentes interativos.

As decisões marcadas com **(proposta)** são minhas e ainda não foram confirmadas por você.

## Intenção

Com as fases 1 e 2, o protótipo navega e reage, mas sempre do mesmo jeito. A fase 3 permite simular regras do produto e movimentos contínuos: mostrar “Saldo insuficiente” quando o valor passa do saldo, somar itens, trocar o tema durante a reprodução e animar uma camada de uma tela para a outra.

Exemplo no fluxo bancário: ao tocar em “Confirmar”, **se** `valor` for menor ou igual a `saldo`, o protótipo subtrai o valor e vai para **Transferência concluída**. **Senão**, abre um overlay de erro.

## Objetivos

1. **Smart Animate:** animar as camadas correspondentes entre duas telas ou variantes.
2. **Variáveis:** definir valores e modos durante a reprodução e refletir a mudança em textos, cores, visibilidade, dimensões e variantes.
3. **Condições:** executar ações diferentes conforme uma expressão, com várias ações por gatilho.
4. Editar esses recursos no painel e preservá-los ao salvar, duplicar e copiar.

## Fora do escopo

- Animações por linha do tempo, vídeo e áudio (`OBJECT_ANIMATION`, `UPDATE_ANIMATION_TIMELINE_STATE`, `UPDATE_MEDIA_RUNTIME`).
- Campos de texto em que a pessoa digita durante a reprodução.
- Variáveis de bibliotecas que não estão em um `.fig` aberto.
- Criar, renomear ou excluir variáveis e coleções. O painel usa as que já existem no arquivo.
- Execução de JavaScript em expressões.

## O que tornaria o resultado ruim

- Alterar o valor da variável no documento por causa de uma reprodução.
- Mostrar um resultado errado em silêncio quando a expressão não é suportada. É melhor avisar.
- Uma condição travar o aplicativo com ações que disparam umas às outras sem fim.
- Uma animação esconder a tela final ou deixá-la inacessível a quem usa movimento reduzido.

## Restrições

- As mesmas da fase 2: tudo local, estado apenas em memória e `source` preservado.
- `apply_variable_mode` edita o documento. A reprodução **não pode** usá-la.
- `eval` e `new Function` são proibidos. As expressões vêm do arquivo e são dados não confiáveis.

## Situação atual no código

- O parser já lê variáveis, coleções, modos e valores por modo dos tipos cor, número, texto e booleano (`extract_variable_value`). Apelidos (`alias`) e expressões chegam como JSON bruto, sem resolução.
- `bound_variables` relaciona o campo de uma camada ao **nome** da variável. Nomes podem se repetir entre coleções. A reprodução precisa do **ID**.
- Os vínculos do Figma ficam em `variableConsumptionMap` e, em componentes, em `parameterConsumptionMap`. O grau de cobertura precisa ser conferido na etapa 1.

## Dados do Figma

Nomes conferidos no schema v101 incluído no projeto. Smart Animate entre variantes foi observado em um arquivo real, sempre com `transitionType: SMART_ANIMATE`, 0,3 s, `OUT_CUBIC` e `easingFunction` `[0, 0, 0.58, 1]`. Variáveis e condições ainda não foram observadas.

| Assunto | Campos |
| --- | --- |
| Smart Animate | `transitionType: SMART_ANIMATE` ou `MAGIC_MOVE`, `transitionShouldSmartAnimate`, `easingType`, `easingFunction` |
| Curvas | `IN_BACK_CUBIC`, `OUT_BACK_CUBIC`, `INOUT_BACK_CUBIC`, `CUSTOM_CUBIC`, `SPRING`, `GENTLE_SPRING`, `CUSTOM_SPRING`, `SPRING_PRESET_ONE`, `SPRING_PRESET_TWO`, `SPRING_PRESET_THREE`, `HOLD` |
| Definir variável | `connectionType: SET_VARIABLE`, `targetVariable`, `targetVariableData` e os campos `targetVariableID` e `targetVariableValue` |
| Trocar modo | `connectionType: SET_VARIABLE_MODE`, `targetVariableSetID`, `targetVariableModeID` |
| Condição | `connectionType: CONDITIONAL`, `conditions`, `conditionalActions[]` com `condition` e `actions[]` |
| Valor | `VariableData` com `value`, `dataType` e `resolvedDataType` |
| Expressão | `expressionFunction` e `expressionArguments[]`: `ADDITION`, `SUBTRACTION`, `MULTIPLY`, `DIVIDE`, `NEGATE`, `EQUALS`, `NOT_EQUAL`, `LESS_THAN`, `LESS_THAN_OR_EQUAL`, `GREATER_THAN`, `GREATER_THAN_OR_EQUAL`, `AND`, `OR`, `NOT`, `IS_TRUTHY`, `STRINGIFY`, `TERNARY`, `VAR_MODE_LOOKUP`, `RESOLVE_VARIANT` |

O schema tem mais de uma forma de guardar o alvo de uma variável. O leitor deve aceitar todas as encontradas, e a gravação deve manter a forma original.

## Abordagens

### Variáveis e condições

**A. Interpretador próprio no TypeScript (recomendada).** Funções puras avaliam a árvore de expressões e executam as ações sobre o estado da reprodução.

- **A favor:** resposta imediata, testável no Node e sem acesso ao documento.
- **Contra:** as regras de modo e apelido passam a existir também no frontend.

**B. Avaliar no Rust por um comando Tauri.**

- **A favor:** reaproveita a resolução de modos que já existe.
- **Contra:** cada clique depende de uma ida ao backend, e o estado temporário precisaria viver nos dois lados.

**C. Converter as expressões em JavaScript.** Descartada: executaria conteúdo do arquivo.

### Smart Animate

**A. Interpolar cópias das camadas com a Web Animations API (recomendada).** Mede as camadas correspondentes nas duas telas e anima posição, tamanho, rotação, opacidade, cor e raio.

- **A favor:** usa o DOM atual e o mesmo mecanismo das transições da fase 1.
- **Contra:** textos com quebra diferente e vetores complexos precisam de dissolução.

**B. View Transitions do navegador.**

- **A favor:** menos código.
- **Contra:** anima capturas de imagem, o que distorce textos e bordas arredondadas ao mudar de tamanho. O suporte depende do WebView do sistema.

**C. Desenhar cada quadro no Skia.** Mais fiel em vetores, mas exige manter dois renderizadores sincronizados durante a reprodução.

**Recomendo A nos dois casos.**

## Como funciona

### Smart Animate

1. Camadas correspondem quando têm o **mesmo nome e o mesmo caminho** de ancestrais na tela **(proposta)**. Nomes repetidos entre irmãos são pareados pela ordem.
2. Camadas correspondentes interpolam. As que só existem na origem somem, e as que só existem no destino aparecem.
3. Texto ou vetor com conteúdo diferente usa dissolução dentro da animação.
4. Preenchimentos de tipos diferentes, como cor e imagem, também usam dissolução.
5. Molas são aproximadas com a função CSS `linear()`, calculada a partir dos parâmetros da curva.
6. Um clique durante a animação conclui a atual antes de iniciar a próxima.
7. Com movimento reduzido ativo no sistema, a troca é instantânea.

### Variáveis

O estado da reprodução ganha:

```ts
variables: Record<string, VariableValue>; // ID da variável -> valor definido na reprodução
modes: Record<string, string>;            // ID da coleção -> modo ativo
```

A leitura de um valor segue esta ordem: valor definido na reprodução, modo ativo, modo da camada ou do ancestral, modo padrão da coleção. Apelidos são seguidos até 16 níveis, e um ciclo é tratado como erro.

Uma função pura aplica os valores a uma cópia da tela: texto, preenchimento e borda, visibilidade, opacidade, raio, dimensões, espaçamentos e propriedades de variante. Mudanças que afetam o Auto Layout exigem recalcular o layout, hoje feito no Rust. **A etapa 1 deve decidir** se o navegador resolve esses casos com `flex` ou se a primeira entrega avisa que o campo não é atualizado.

### Condições e várias ações

- As ações de um gatilho rodam em ordem, e cada uma enxerga o efeito das anteriores.
- Uma condição executa o primeiro ramo verdadeiro. O ramo sem condição é o “Senão”.
- A execução para na primeira ação que muda de tela **(proposta, a conferir no Figma)**.
- Limite de 100 ações por gatilho e 32 níveis de aninhamento. Ao passar do limite, a reprodução para e avisa.
- Divisão por zero, tipos incompatíveis, variável ausente ou função desconhecida interrompem aquela interação e mostram um aviso discreto no player, sem encerrar a reprodução.

### Painel

- A ligação passa a ter uma **lista de ações** reordenável.
- **Definir variável:** variável, operação (definir, somar ou subtrair) e valor fixo ou outra variável.
- **Trocar modo:** coleção e modo.
- **Condição:** `variável`, `comparador` e `valor`, unidos por **E** ou **Ou**, com “Então” e “Senão”.
- Expressões do Figma que não cabem nesse formato aparecem como texto somente leitura e são preservadas. Não há editor livre de expressões **(proposta)**.
- O player ganha um painel opcional com os valores atuais das variáveis e o botão **Restaurar valores**.

### Gravação e cópia

- O modelo de ligação da fase 1 tem uma ação. Ele passa a ter `actions[]`, com a primeira ação equivalente aos campos atuais. A leitura marca hoje esses casos como `MULTIPLE` e `CONDITIONAL`, sem perda.
- `remap_value` já atualiza destinos dentro de ações condicionais ao duplicar. A cópia para o Figma descarta uma interação inteira se qualquer ramo apontar para uma tela não copiada. Isso continua, porque um “Se” sem o “Senão” mudaria a regra.
- A cópia precisa levar as variáveis referenciadas pelas ações, e não só pelas camadas.

## Etapas

1. **Arquivo real e medição.** Obter um `.fig` com as três funcionalidades, conferir as tabelas, comparar com a reprodução do Figma e decidir sobre o Auto Layout.
2. **Várias ações e variáveis**, com o interpretador e a atualização da tela.
3. **Condições**, com o editor e os limites de execução.
4. **Smart Animate** entre variantes e depois entre telas. É entre variantes que o arquivo real o usa.
5. **Curvas** personalizadas e molas.

Smart Animate não depende das etapas 2 e 3 e pode ser feito antes, se for a prioridade.

## Testes

- **Node:** uma tabela de casos por função de expressão, incluindo erros e limites; ordem das ações; resolução de modos e apelidos; pareamento de camadas; prova de que o documento original não muda.
- **Rust:** salvar, duplicar e copiar várias ações, ramos aninhados e variáveis, mantendo o que o painel não mostra.
- **Interface:** transferência aprovada e recusada conforme o saldo, reinício restaurando os valores e uma camada animada entre duas telas, com e sem movimento reduzido.
- **Desempenho:** animação de 200 camadas correspondentes, com a meta de manter 60 quadros por segundo no computador de referência.
- **Manual:** comparar com a reprodução do Figma e abrir nele um arquivo salvo pelo Vibe Web.

## Riscos

| Risco | Como reduzir |
| --- | --- |
| Regra de pareamento diferente da usada pelo Figma | Comparar lado a lado na etapa 1 |
| Auto Layout não recalculado após mudar um texto | Decisão explícita na etapa 1 e aviso no player |
| Variáveis com o mesmo nome | Usar o ID em toda a reprodução |
| Expressão maliciosa ou infinita no arquivo | Interpretador sem `eval`, com limites de ações e de profundidade |
| Escopo grande demais para uma entrega | Etapas independentes, cada uma utilizável |

## Decisões em aberto

1. **O que vem primeiro: regras ou movimento?** Recomendo variáveis e condições, porque validam o comportamento do produto. Smart Animate melhora a aparência.
2. **As condições devem orientar o código gerado?** Recomendo decidir depois que o agente já receber a navegação simples, tratada nas decisões em aberto da fase 2.

## Livre para quem implementar

Organização dos módulos, visual do editor de condições e a técnica de medição das camadas, desde que os limites, os avisos e os testes acima sejam atendidos.
