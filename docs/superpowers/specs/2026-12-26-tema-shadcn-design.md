# Tema shadcn/ui com escolha guiada e personalização avançada

Proposta aprovada para planejamento em 26/12/2026. Este documento descreve o comportamento desejado. O [plano de implementação](../plans/2026-12-26-tema-shadcn.md) organiza as entregas. O comportamento atual está em [Temas e fórmulas](../../temas-e-formulas.md).

## O que motivou a mudança

Na revisão do Figmify em Chromium, com base Gray e destaque Green, o conteúdo do cartão escuro produziu uma mesma imagem para sete estilos a 0,5 rem. Selecionar Lyra e voltar a Vega manteve os cantos retos. A comparação usou respostas do motor Rust reproduzidas no IPC do Studio em 1100 × 700 e 1440 × 900, com editor claro e escuro.

O [kit local](../../../src-tauri/src/figma/shadcn_kit/variables.rs) distingue alturas, espaçamentos, fontes e raios. A [prévia atual](../../../src/design-system/ShadcnThemeDialog.tsx) tem medidas fixas, o [formulário](../../../src/lib/shadcnTheme.ts) sempre informa um raio e o [motor](../../../src-tauri/src/design_systems/shadcn_theme.rs) recalcula os raios de cartão e etiqueta. A [revisão](../../../src-tauri/src/design_systems/shadcn_theme/studio.rs) só compara o raio do controle. Em uma biblioteca nova, Vega mudou cartão de 12 para 10 px e etiqueta de 999 para 6 px sem mostrar esses ajustes. Abrir o modal com os padrões atuais já propôs 31 trocas de cor.

O formulário também anulou o efeito dos parâmetros colados. CSS com apenas uma variável desconhecida permitiu aplicar a paleta inteira. Em sete dos dez destaques disponíveis com Gray, o texto do botão principal falhou em pelo menos um modo. São exemplos de regressão do kit local, sem pretensão de reproduzir todo componente instalado em qualquer projeto.

## Jornada de quem escolhe um tema

1. **Abrir no tema atual.** As entradas existentes em Assets e Tokens abrem o mesmo diálogo. A referência é o quadro ativo e a biblioteca vinculada. Quando os modos divergem entre telas, mostrar “Vários” e manter os modos de cada uma até uma ação explícita. Se não houver biblioteca compatível, mostrar o que será criado e em qual documento. Abrir, inspecionar, comparar e cancelar não modificam o projeto.
2. **Escolher em Temas prontos.** Destacar “Tema atual”, favoritos e cartões com miniaturas reais da composição sugerida, nome, descrição curta e origem. Distinguir “Figmify”, “shadcn/ui” e “Do projeto”. As quatro combinações do protótipo são exemplos locais. Mostrar todos os estilos na personalização. Reservar o selo oficial para configurações com origem e versão verificadas. Uma combinação alterada passa a “Personalizado”, preservando a referência de origem.
3. **Experimentar.** Oferecer cor de destaque, “Manter minha cor ao trocar de tema”, “Restaurar tema” e alternância entre Atual e Proposta na mesma posição. Ao trocar de tema com personalizações, oferecer manter os ajustes ou usar os valores do novo tema, com opção de voltar. Cada troca é reversível até aplicar.
4. **Conferir.** Uma amostra do kit do Canvas contém cartão, etiqueta, campo com ícone, foco, botões primário e secundário. A prévia fica visível enquanto os controles rolam. Claro e Escuro alteram só a visualização. A escolha de modo das telas e a classe inicial do site são decisões separadas na revisão. Estilos afetam elementos vinculados. Informar se faltarem vínculos ou fontes.
5. **Aplicar.** O rodapé mostra escopo e alterações relevantes. Sem mudança efetiva, desabilitar Aplicar. Uma edição simples pode ser aplicada ao Canvas diretamente com resumo visível. Exigir revisão explícita para mudanças em outros documentos, criação de coleções, substituição de fórmulas ou aliases, substituição integral de tema e escrita em disco. “Cancelar” e Escape preservam o estado original. Avisar antes de descartar ajustes pendentes. Durante gravação, impedir fechamento ou segundo envio que sugira cancelamento.

## Jornada de quem personaliza

**Avançado** usa o mesmo rascunho. Uma troca de aba não apaga ajustes, seleção de variável ou texto de importação. Separar grupos recolhíveis, com indicadores de ajustes e ações de restaurar por campo, modo e tema.

- **Aparência** reúne os oito estilos, espaçamento e alturas derivados do kit, cantos automáticos ou personalizados e ajuste de densidade por medidas compatíveis com o Canvas. Preservar os valores próprios de botão, cartão e etiqueta. Lyra impõe zero enquanto selecionado. Retornar ao modo anterior recupera o automático ou o valor manual. Mostrar o alcance de cada ajuste.
- **Cores** reúne as cinco bases e dez destaques locais, variáveis semânticas, edição OKLCH por modo, opacidade e inversão de luminosidade opcional. Iniciar no modo visualizado. Selecionar um token de gráfico, barra lateral, erro ou foco revela a amostra correspondente. Indicar quando um ajuste manual prevalece sobre a paleta.
- **Tipografia e efeitos** oferece valores do estilo, fontes e sombras suportadas. Identificar fontes ausentes e substituição efetiva. Diferenciar sombra de demonstração e variável exportada de um efeito já vinculado a uma camada.
- **Acessibilidade** indica elemento, modo e correção reversível. Verde #16A34A com texto branco no Claro tem 3,30∶1. Texto #09090B produz 6,04∶1 com o mesmo fundo. Preservar o Escuro, que já tem 8,73∶1. A lista expandida inclui todos os pares avaliados e separa texto de bordas e foco. Não mudar cores importadas silenciosamente.
- **Importar** aceita código compatível de preset, URL e flags do Create e CSS do tweakcn. “Ler preset” interpreta uma vez, sem executar comandos ou buscar endereços. Apresentar campos reconhecidos, ignorados e incompatíveis antes de incorporar. Mesclar com o tema atual é o padrão. Substituir exige indicar os valores completados. Uma entrada sem valores úteis não habilita aplicação. Rascunhos inválidos mantêm o erro junto à entrada e ocultam a prévia obsoleta. Cancelar importação recupera o rascunho anterior.
- **Código** contém biblioteca de ícones e destino de sincronização quando aplicáveis. Exibir o que muda apenas na configuração do shadcn. O kit do Canvas mantém seus ícones Lucide. “Copiar CSS” permanece disponível para um resultado válido, inclusive sem repositório.
- **Meus temas** permite salvar uma cópia, nomear, renomear, favoritar, reutilizar e excluir com confirmação. Salvar uma combinação é independente de aplicar ou sincronizar. Proposta de armazenamento por projeto em arquivo próprio, com gravação explícita. Sem repositório, oferecer sessão temporária rotulada e cópia de CSS.

## Regras de aplicação

- Distinguir estilo de componentes, paleta de cores e preset completo. A seleção de um estilo isolado preserva a paleta. Um preset informa as escolhas que contém. Não substituir o perfil ativo nem a base local por uma importação.
- Usar o mesmo resultado resolvido para prévia, comparação, CSS e aplicação. Comparar apenas alterações efetivas, incluindo modos por quadro, valores derivados, fórmulas, arquivos e itens ignorados. Um valor herdado apenas para desenhar a amostra não constitui uma edição.
- Se o documento, perfil ou arquivo mudar durante a edição, preservar o rascunho e solicitar nova revisão do que ficou diferente. Respostas antigas não podem autorizar uma aplicação. Mudança de projeto encerra o vínculo com o rascunho anterior.
- A aplicação no Canvas segue histórico por documento, propagação da biblioteca e salvamento normal do desenho. Sincronizar código começa desmarcado. Listar o perfil persistido e cada arquivo efetivamente alterado. Desfazer no Canvas não reverte o disco. Não sobrescrever uma folha externa inteira sem conhecer o destino e a região gerenciada.
- O modo **React do projeto** é opcional. Iniciar por ação explícita com a aprovação do Workbench. Mostrar o componente real e apenas os valores CSS que o projeto pode consumir em um documento descartável. Manter o modo do Canvas disponível offline. Não editar TSX, instalar bibliotecas, iniciar Vite automaticamente ou prometer que a configuração de estilo transforma componentes existentes.

## Critério de produto

Uma pessoa deve conseguir escolher, comparar e aplicar um tema sem conhecer CSS, OKLCH ou o conceito de token. Quem edita uma variável deve conseguir identificar a origem do valor, o efeito nos dois modos e o que será gravado antes de confirmar. O comportamento precisa permanecer utilizável em 1100 × 700 com teclado e sem rolagem horizontal.

## Referências

- [Especificação da biblioteca e dos modos](2026-12-25-shadcn-figma-design-system-design.md) e [decisões do produto](../../product-decisions.md).
- [Componentes React no Code Connect](2026-12-26-code-connect-componentes-design.md).
- [Presets do shadcn](https://ui.shadcn.com/docs/registry/api-reference) e [CLI do shadcn](https://ui.shadcn.com/docs/cli). Conferir cada formato contra a versão fixada no Figmify antes de prometer compatibilidade.
