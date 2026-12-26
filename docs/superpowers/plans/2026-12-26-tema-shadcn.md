# Tema shadcn/ui — Plano de implementação

> As 12 tarefas foram implementadas em sequência, com um subagente de implementação e uma revisão independente por tarefa. Consulte a [validação final](#validação-final).

**Objetivo** — permitir escolher, personalizar, comparar e aplicar um tema com segurança, preservando o projeto até a confirmação.

**Arquitetura** — o Rust lê o estado atual e prepara uma única proposta com valores efetivos, operações e diferenças. A interface mantém um único rascunho para Temas prontos e Avançado. A galeria, a revisão e a prévia React consomem o resultado, sem reproduzir o motor de temas.

**Tecnologias** — React 19, TypeScript, Tailwind CSS v4, Tauri v2, Rust, Node.js 24, pnpm, Playwright e Workbench Vite.

**Especificação** — [Tema shadcn/ui com escolha guiada e personalização avançada](../specs/2026-12-26-tema-shadcn-design.md).

## Restrições gerais

- UI e documentação em pt-BR. Identificadores, comentários e nomes de testes em inglês. Preservar identificadores, chaves existentes e referências de teste do Figmify.
- Figma offline. Preservar Radix UI e Base UI, coleções independentes, aliases e fórmulas. A ponte MCP de Design permanece em memória, com `allow_disk_sync = false`. Nenhuma alteração nos componentes instalados ou instalação automática.
- Todo caminho relativo usa `src-tauri/src/acp/files.rs`. Usar gravação atômica por arquivo. Nunca enviar CSS bruto importado ao iframe, executar flags, buscar URLs coladas ou persistir dados de acesso.
- Para cada alteração IPC indicada abaixo, atualizar em conjunto `src-tauri/src/lib.rs`, `src/lib/tauri.ts`, `src/types/index.ts` e `tests/studio/tauri.mjs`. Usar camelCase, registrar novos comandos, manter `invokeWithWorkspace` na aplicação e tirar leitura pesada da thread principal. Rodar `pnpm check:harness`.
- Ler as instruções dos módulos tocados. Aplicar as skills de Design System, IPC, operações de editor, testes do Studio e QA visual conforme a tarefa. Atualizar a documentação sobre comportamentos entregues no mesmo conjunto. Commit e push somente a pedido.
- Executar os testes novos antes e depois de cada mudança. Antes, confirmar a falha indicada pela tarefa. Ao final, todos os casos do comando associado devem passar. Após alterações em TSX ou no mock, reconstruir o Studio antes de validar. Ao criar módulos, atualizar os mapas locais de `AGENTS.md` na própria tarefa.

## Pontos de revisão

1. Quadro claro com identificadores personalizados e tela escura vizinha. Abrir e cancelar deve preservar ambos e todo o histórico (1 e 3).
2. Raio manual zero, automático ou 16 px ao entrar e sair de Lyra. Preservar a escolha anterior e o raio da etiqueta (2).
3. CSS parcialmente útil, somente desconhecido ou inválido após uma prévia válida. Nenhuma autorização antiga pode permanecer ativa (4 e 7).
4. Alteração externa ou falha na segunda gravação durante a revisão. Evitar sobrescrita e sucesso parcial silencioso (3 e 5).
5. Prévia React aberta em outra tela, mudança de projeto ou recarga do Vite. Não vazar valores do rascunho nem encerrar a sessão de outro consumidor (11).

---

## Entregas e dependências

| Entrega | Tarefas | Resultado verificável |
| --- | --- | --- |
| 1. Confiabilidade | 1 → 2 → 3, depois 4 e 5 | O modal atual abre sem alterações, representa o estilo, importa corretamente e aplica apenas o revisado. |
| 2. Experiência guiada | 6 → 7 → 8 | A pessoa escolhe e compara temas, corrige contraste e personaliza sem perder o rascunho. |
| 3. Catálogo e reutilização | 9 e 10, após 8 | Presets verificados, favoritos e temas do projeto. As duas tarefas podem ser validadas separadamente. |
| 4. React e validação final | 11 após 8, 12 após 9–11 | Prévia opcional do projeto e confirmação em ambas as bases. |

Cada entrega deve permanecer utilizável sozinha. A prévia React não bloqueia a correção da prévia do Canvas. A especificação acompanha o plano e dispensa acesso ao protótipo temporário.

### Comandos de verificação

Usar os nomes abaixo nas tarefas. Os filtros Rust devem executar os testes indicados, sem aceitar um resultado de zero testes.

| Nome | Comando |
| --- | --- |
| Motor | `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib shadcn_theme` |
| Editor | `pnpm test:rust && pnpm test:figma` |
| Modelo | `node --experimental-strip-types --test tests/shadcnTheme.test.mjs` |
| Studio | `pnpm build && pnpm exec playwright test --config tests/studio/playwright.config.mjs shadcn-canvas.spec.mjs` |
| React | `pnpm build && pnpm exec playwright test --config tests/studio/playwright.config.mjs component-catalog.spec.mjs shadcn-canvas.spec.mjs` |

## Entrega 1 — Corrigir o fluxo atual

### 1. Abrir no estado efetivo do documento

**Arquivos.** Criar `src-tauri/src/design_systems/shadcn_theme/current.rs`. Alterar `src-tauri/src/design_systems/shadcn_theme.rs`, `src/App.tsx`, `src/lib/shadcnTheme.ts`, `src/design-system/ShadcnThemeDialog.tsx`, o contrato IPC e `tests/studio/shadcn-canvas.spec.mjs`.

**Interface.** Novo comando `get_shadcn_theme_context` com `{ docId, frameId }` opcionais. Retorna `ThemeContext` com identificação da origem, coleção e modos ativos, valores atuais por modo, estilo efetivo, configuração detectada, disponibilidade de sincronização e revisão da origem. Expor `draftFromContext(context: ThemeContext): ShadcnThemeDraft`.

- [x] Criar `opens_existing_theme_without_changes` com a biblioteca nativa e uma cópia com IDs arbitrários. Conferir `assert!(preview.changes.is_empty())`. No Studio, abrir Claro + Maia com outro quadro Escuro, verificar “Vários”, aplicar desabilitado e cancelar sem IPC de escrita. Corrigir o cenário antigo que usa 10:10 em vez de 10:11 para Claro e 10:11 em vez de 10:12 para Escuro.
- [x] Rodar Motor e Studio. Confirmar o padrão incorreto Escuro/Vega ou a alteração de cores sem edição.
- [x] Resolver o quadro por documento e ID, coleção por identidade e modo pelos metadados da coleção, inclusive herança e padrão. Priorizar o Canvas vinculado, depois o perfil e a configuração detectada para campos ausentes. Rotular valores personalizados, estilos legados e origem sem biblioteca. Não deduzir uma paleta exata por similaridade.
- [x] Remover o teste de ID fixo em `App.tsx`. Separar `previewMode` local, `activeColorMode` opcional de aplicação e modo inicial do site. Inicializar uma vez por abertura. Adicionar ao pedido da UI o campo opcional `sourceRevision` e uma lista de alterações explícitas `edits`. Com revisão válida, partir do estado efetivo, sem executar a composição de preset legado para campos ausentes. Sem revisão, manter a semântica do MCP. A revisão deve refletir os valores relevantes do documento e do perfil, sem depender do contador de envio da janela.
- [x] Repetir Motor, Modelo e Studio. Verificar que uma atualização externa de configuração não apaga a edição e que reabrir relê o estado aplicado mesmo sem sincronização.

### 2. Resolver medidas por estilo e renderizar a mesma composição

**Arquivos.** Usar `src-tauri/src/figma/shadcn_kit/variables.rs` como referência. Alterar `src-tauri/src/design_systems/shadcn_theme.rs`, `src-tauri/src/design_systems/shadcn_theme/studio.rs`, `src/lib/shadcnTheme.ts`, `src/design-system/ShadcnThemeDialog.tsx` e IPC. Criar `src/design-system/ThemeCanvasPreview.tsx`. Testar em `tests/shadcnTheme.test.mjs` e `tests/studio/shadcn-canvas.spec.mjs`.

**Interface.** Acrescentar `metrics` ao resultado de prévia com `radiusControl, radiusCard, radiusBadge, spacingControlX, spacingControlY, spacingCard, spacingGap, sizeControlSm, sizeControlMd, sizeControlLg, fontSans`. Medidas em px. Distinguir `current`, `style` e `custom` para a origem do raio. Manter valor manual separado do bloqueio temporário.

- [x] Escrever `style_metrics_follow_native_kit` percorrendo os oito estilos e comparando os campos com `shadcn_style_values`. No Studio, medir altura, raio e padding com a mesma cor. Exigir `expect([vega, nova, maia, mira]).toEqual([36, 32, 40, 28])` para alturas. Testar os dois modos, Vega → Lyra → Vega automático e com 0 e 16 px manuais.
- [x] Rodar Motor, Modelo e Studio. Confirmar o cartão fixo e o zero persistente.
- [x] Resolver os valores atuais do modo escolhido ou, na ausência deles, os valores do kit. “Do estilo” restaura os valores nativos. Aplicar ajustes explícitos por último, respeitando Lyra. Usar raios nativos independentes no automático. Para raio manual, manter a regra atual de derivados e apresentar todos na revisão. Não gravar uma fonte substituta por falta da fonte local.
- [x] Substituir `ThemeModeCard` pela amostra da especificação. Ajustar layout, fonte, sombra e raios por elemento. Para a regressão visual, usar respostas de referência verificadas contra Rust e comparar recortes sem o nome do estilo. Rever as descrições dos oito estilos com base nas diferenças reais.
- [x] Repetir Motor, Modelo e Studio. Verificar Vega 8/12/999 e Maia 14/20/999 para controle, cartão e etiqueta, Lyra 0/0/0 com fonte monoespaçada e Nova mais compacto que Vega.

### 3. Aplicar exatamente as mudanças revisadas

**Arquivos.** Criar `src-tauri/src/design_systems/shadcn_theme/plan.rs`. Alterar o motor e `studio.rs`, `src-tauri/src/editor/ops.rs`, `src-tauri/src/editor/library.rs`, `src-tauri/src/mcp_server/tests.rs`, contrato IPC, `src/design-system/ThemeStudio.tsx` e `src/design-system/ShadcnThemeDialog.tsx`.

**Interface.** `prepare_theme(ws: &WorkspaceState, input: &ShadcnThemeInput) -> AppResult<ThemePlan>`. O plano interno contém operações por documento e alterações do perfil. A projeção pública inclui diferenças, quadros afetados, conversões de fórmula, avisos e `reviewId`. O comando da UI recebe o identificador revisado como argumento separado. O MCP continua usando `apply_theme_to_workspace_as` em memória.

- [x] Criar `review_matches_every_applied_change`, `stale_review_cannot_mutate` e `failed_second_document_preserves_history`. Comparar os valores antes/depois com a lista, incluindo os três raios. Cobrir edição de uma cor com alias e Mix em outras variáveis, coleção parcial, biblioteca ausente e documentos com IDs repetidos.
- [x] Rodar Motor e Editor. Confirmar a ausência dos raios derivados e a divergência na troca de documento.
- [x] Gerar a comparação e as operações a partir do mesmo conjunto de valores editados. Distinguir alteração de modo de escrita de variáveis. Identificar as operações por documento, coleção, variável, modo e quadro. Criar coleções ausentes por operação desfazível. Omitir transações vazias. Manter fórmulas intocadas salvo substituição explícita revisada.
- [x] Preparar alterações em cópias dos documentos, histórico e perfil necessários com `execute_in_workspace`. Publicar somente após sucesso completo. Manter a propagação em `library.rs` e o histórico por documento. Validar a origem e recomputar a proposta ao confirmar. Se o resultado mudou, pedir nova revisão sem perder o rascunho.
- [x] Mostrar o alcance real, inclusive troca de estilo em outras telas. Preservar os modos de cor por padrão. Exigir revisão para mudanças amplas conforme a especificação. Não habilitar Aplicar com proposta vazia. Cobrir desfazer, refazer, salvar e reabrir um documento temporário, inclusive a propagação de biblioteca.
- [x] Repetir Motor e Editor, executar Studio e conferir o teste MCP de aplicação exclusivamente no Canvas, inclusive com `syncToCode: true`.

### 4. Importar valores sem sobrescrever o rascunho em silêncio

**Arquivos.** Extrair a leitura de preset e CSS de `src-tauri/src/design_systems/shadcn_theme.rs` para `src-tauri/src/design_systems/shadcn_theme/import.rs`. Criar `src/design-system/ThemeImport.tsx`. Alterar o diálogo, `src/lib/shadcnTheme.ts`, IPC, `tests/shadcnTheme.test.mjs` e `tests/studio/shadcn-canvas.spec.mjs`.

**Interface.** `parse_shadcn_theme_import({ kind, text })` devolve `ThemeImportResult` com campos normalizados, valores por modo, itens ignorados e incompatibilidades. `mergeThemeImport(draft, result, strategy)` usa `merge` ou `replace`. O texto colado não acompanha o formulário após incorporação.

- [x] Cobrir `preset_fields_reach_draft_once` com `?style=nova&theme=blue&radius=0.75rem&iconLibrary=tabler&baseColor=slate` e `--style lyra --theme blue`. Verificar que mudar depois para Maia funciona. Rejeitar importação vazia ou apenas `--not-a-color`. Testar CSS válido seguido de erro, duplicatas, parâmetros codificados, valores desconhecidos, transparência e o limite de 256 KiB para CSS.
- [x] Rodar Motor, Modelo e Studio. Confirmar valores anulados pelo formulário e aplicação habilitada sem tokens úteis.
- [x] Interpretar o texto offline, preservando validações de seletores, cores e raio. Aceitar os blocos já suportados, incluindo `@theme inline`. Listar valores incompatíveis, ignorados e completados. Preservar a base local. Permitir revisar a mesclagem antes de incorporá-la. Cancelar deve recuperar os ajustes OKLCH, fonte e sombra anteriores.
- [x] Invalidar prévia, revisão e cópia de CSS em caso de erro ou processamento pendente. Usar `holdAnswer` de `tests/studio/app.mjs` para entregar respostas fora de ordem e fechar/reabrir durante uma solicitação. Só a última resposta da abertura atual pode habilitar as ações.
- [x] Repetir Motor, Modelo e Studio. Validar que alterar apenas uma variável não redefine o outro modo nem apaga ajustes independentes.

### 5. Revisar e proteger a sincronização

**Arquivos.** Criar `src-tauri/src/design_systems/shadcn_theme/sync.rs` e `src/design-system/ThemeReview.tsx`. Alterar `plan.rs`, o motor, `src-tauri/src/design_systems/mod.rs`, `src-tauri/src/design_systems/registry.rs`, `src/App.tsx`, o diálogo, o contrato IPC e o cenário do Studio.

**Interface.** `prepare_code_sync(ws: &WorkspaceState, plan: &ThemePlan) -> AppResult<CodeSyncPlan>`. Aceitar `siteMode?: "light" | "dark"` separadamente de `activeColorMode`, mantendo o HTML quando ausente no fluxo da UI. A UI recebe somente destino relativo, tipo de alteração, compatibilidade, avisos e diferenças relevantes. Incorporar a revisão dos arquivos no `reviewId`.

- [x] Criar `sync_preflight_rejects_stale_files` e `sync_failure_restores_previous_files`. Usar diretórios temporários com as duas bases, destino externo sem importação comprovada, configuração inválida, arquivo ausente, link simbólico, edição concorrente e erro induzido na segunda gravação. Conferir disco, memória e histórico.
- [x] Rodar Motor e Studio. Confirmar que o fluxo atual não detecta todas as divergências.
- [x] Só preparar escrita mediante escolha explícita. Conferir `tailwind.css`, `cssVariables`, carga da folha e propriedade do destino. Nos projetos gerados, revisar `src/styles/theme.css`, `.figmify/design-systems.json`, configuração, eventuais backups do perfil e HTML efetivamente alterados. Em projeto externo com destino ambíguo, liberar Canvas e cópia de CSS e explicar o impedimento.
- [x] Preservar classes do HTML quando o usuário não pediu alteração, base local, registries e campos desconhecidos. Atualizar estilo e ícones apenas quando escolhidos. Não executar migração de TSX ou instalação. Reutilizar o gerador das declarações CSS para copiar e gravar, distinguindo o complemento Tailwind da folha do projeto.
- [x] Sob a reserva de turno, conferir as versões novamente, preparar os arquivos e manter os originais para recuperação. Em erro, restaurar gravações próprias sem apagar edição concorrente e descartar o estado preparado. Comunicar quais arquivos exigem recuperação se ela falhar. Não prometer atomicidade de vários arquivos em caso de interrupção do processo.
- [x] Repetir Motor, Editor e Studio. Confirmar lista real de arquivos, aviso de que desfazer não reverte disco, mudança apenas de código sem histórico falso e ausência de escrita ao cancelar. Atualizar `docs/temas-e-formulas.md` com o contrato entregue.

## Entrega 2 — Escolha guiada e personalização

### 6. Montar o diálogo com uma galeria e um rascunho compartilhado

**Arquivos.** Alterar `src-tauri/src/design_systems/shadcn_theme/current.rs` e IPC. Criar `src/design-system/ThemeGallery.tsx`, `src/design-system/useThemeDraft.ts` e `src/lib/themeDraft.ts`. Alterar `src/design-system/ShadcnThemeDialog.tsx`, `src/design-system/ThemeCanvasPreview.tsx`, `src/lib/shadcnTheme.ts`, `tests/shadcnTheme.test.mjs` e `tests/studio/shadcn-canvas.spec.mjs`.

**Interface.** `ThemeDraftState` mantém a origem, o rascunho editável, a última seleção, os ajustes explícitos, o modo observado e a proposta revisada. Expor `reduceThemeDraft(state: ThemeDraftState, action: ThemeDraftAction): ThemeDraftState` e `ThemeGalleryEntry` com identidade, nome, descrição, origem e valores normalizados.

- [x] Adicionar `gallery_keeps_color_and_restores_selection`. Selecionar Vega, manter o destaque e trocar para Nova. Conferir mesma cor, dimensões diferentes e restauração do tema. Testar Atual → Proposta → Atual, com o rascunho intacto e nenhuma aplicação.
- [x] Rodar Modelo e Studio e confirmar a ausência da galeria.
- [x] Abrir em “Temas prontos” com tema atual e combinações locais Vega, Nova, Maia e Lyra. Preservar o exemplo Gray/Green do diagnóstico como caso de teste. Usar combinações com contraste verificado para recomendações. Incluir as medidas e cores das combinações locais em `ThemeContext` no contrato IPC da tarefa 1. Montar as miniaturas sem uma requisição por cartão, com descrição sem reticências. “Manter minha cor” conserva também o texto associado nos dois modos.
- [x] Separar o estado de navegação do conteúdo enviado ao Rust. Trocar de aba, comparar e alternar a prévia não devem gerar operações. Ao abandonar ajustes, permitir manter, substituir ou cancelar. Restaurar retorna à seleção de origem. Exibir “Personalizado” após mudanças.
- [x] Repetir Modelo e Studio. Verificar entradas por Assets e Tokens, controles com rolagem independente, prévia e ação principal acessíveis nos dois tamanhos. Migrar os testes antigos para abrir Avançado antes de editar controles técnicos.

### 7. Organizar a edição avançada e o foco

**Arquivos.** Criar `src/design-system/ThemeAdvanced.tsx`. Alterar `src/design-system/ThemeStudio.tsx`, o diálogo, a amostra, a revisão, o importador, `src-tauri/src/design_systems/shadcn_theme/plan.rs`, o contrato IPC, `src/lib/themeDraft.ts`, `tests/shadcnTheme.test.mjs` e `tests/studio/shadcn-canvas.spec.mjs`. Estender o contrato de medidas da tarefa 2 para os ajustes de densidade.

**Interface.** Ações `editField`, `resetField`, `resetMode` e `resetTheme` no redutor. `metricOverrides` aceita somente as chaves de espaçamento e altura do kit. Validar números finitos não negativos, alturas positivas e tamanhos em ordem crescente.

- [x] Criar `advanced_edits_survive_navigation` e `keyboard_stays_in_theme_dialog`. Cobrir primária personalizada, inversão, troca de destaque, restauração por modo, densidade, fonte indisponível, erro junto à entrada, Tab e Shift+Tab nos extremos, Escape e retorno ao acionador.
- [x] Rodar Modelo e Studio. Confirmar foco externo e perda de contexto na edição.
- [x] Agrupar Aparência, Cores, Tipografia e efeitos, Acessibilidade, Importar e Código. Oferecer todos os estilos, bases e destaques. Informar ajustes manuais que ocultam mudanças de paleta e permitir removê-los individualmente. Mostrar limite do efeito de fontes, sombras e ícones. Descrever em Código a diferença entre configuração e componentes instalados.
- [x] Ligar edição de densidade ao plano de variáveis de Style, revisão e histórico. Derivar amostras de gráfico, barra lateral, erro e foco da seleção semântica. A edição acompanha o modo da prévia sem alterar as telas. Ocultar configuração de código inaplicável e manter o acesso a “Copiar CSS”.
- [x] Implementar foco inicial, contenção do foco, seleção de abas por setas, foco visível, anúncios de erro e restauração. Proteger descarte com alterações e impedir envio duplo, Escape ou clique fora durante a gravação. Atualizar casos de cancelamento existentes para o novo fluxo.
- [x] Repetir Motor, Modelo e Studio. Testar modal aberto enquanto chega uma atualização externa e conferir que a troca de projeto invalida qualquer solicitação antiga.

### 8. Unificar contraste e oferecer correção reversível

**Arquivos.** Alterar `src-tauri/src/design_systems/shadcn_theme.rs`, `src-tauri/src/design_systems/shadcn_theme/studio.rs`, `src/lib/themeStudio.ts`, `src/design-system/ThemeStudio.tsx`, a galeria, o contrato IPC e os testes de tema e Studio.

**Interface.** `contrastPairs` no resultado do Rust contém modo, tokens, razão sem arredondamento, mínimo, classificação e sugestão opcional. Derivar os avisos existentes da mesma lista. A UI só formata e solicita edição do token indicado.

- [x] Criar `contrast_fix_only_changes_failing_mode`. Para Gray/Green exigir 3,30 e 8,73 antes, 6,04 e 8,73 depois. Confirmar `--primary` intacto e desfazer local. Cobrir transparência, 4,499, 4,5 e 7, mais de quatro falhas e dez destaques nos dois modos.
- [x] Rodar Motor, Modelo e Studio. Confirmar a divergência entre a tabela de cinco pares e os onze pares do motor.
- [x] Calcular todos os pares no mesmo espaço de cor da amostra do Canvas, compondo a transparência. Avaliar texto normal a 4,5∶1, AAA a 7∶1 e indicadores avaliados a 3∶1 antes de arredondar. Preservar literais CSS originais na exportação. Mostrar que a análise cobre os pares testados.
- [x] Exibir resumo junto à prévia e lista completa no avançado. Oferecer troca do texto entre #09090B e branco somente quando atingir o mínimo. Permitir conferir e desfazer. Se nenhum candidato resolver, abrir a edição do par. Não corrigir automaticamente importações. Filtrar recomendações que falhem na verificação.
- [x] Repetir Motor, Modelo e Studio. Confirmar que alertas são acionáveis nos dois modos e que valores de contraste baixos permanecem revisáveis. Atualizar `docs/guia-de-uso.md` e `docs/temas-e-formulas.md`.

## Entrega 3 — Presets oficiais e temas do projeto

### 9. Validar presets oficiais e códigos do Create

**Arquivos.** Criar `src-tauri/src/design_systems/shadcn_theme/presets.rs` e `src-tauri/src/design_systems/shadcn_theme/presets.json`. Alterar `import.rs`, `current.rs`, `src/design-system/ThemeGallery.tsx`, `src/design-system/ThemeImport.tsx`, o contrato IPC e os testes do Studio. Consultar `src-tauri/src/design_systems/shadcn_cli.rs` para a versão fixada.

**Interface.** `decode_preset(code: &str) -> AppResult<ThemeImportResult>` alimenta o importador da tarefa 4. Incluir no contexto entradas oficiais compatíveis com `sourceVersion`, identificador, origem verificável e valores normalizados. Usar a mesma estrutura de cartões da tarefa 6.

- [x] Verificar os formatos suportados na versão fixada, atualmente `shadcn@4.24.1`. Registrar exemplos públicos de entrada e resultado esperado, cobrindo Radix e Base UI. Conferir a paridade do interpretador local com a saída oficial da versão fixada para os formatos compatíveis. Diferenciar estilo isolado, preset oficial publicado e configuração personalizada criada no site. Não promover um código criado pelo usuário a preset oficial.
- [x] Escrever `official_preset_roundtrips_supported_fields` com esses exemplos e casos de código inválido, versão desconhecida, biblioteca ausente, base divergente e parâmetros sem equivalente. Rodar Motor e confirmar que o parser anterior não decodifica códigos.
- [x] Implementar leitura local dos formatos verificados, sem invocar a CLI durante abertura ou digitação. Para formato incompatível, orientar a importar CSS ou parâmetros explícitos. Oferecer importação parcial somente após exibir as diferenças. Publicar no catálogo local apenas presets de origem verificável. Se não houver preset oficial verificado, ocultar essa seção e registrar a lacuna na entrega.
- [x] Repetir Motor e Studio com rede indisponível. Verificar que uma atualização do catálogo não altera temas já salvos. Documentar formatos suportados, diferenças e origem dos dados.

### 10. Guardar temas nomeados e favoritos

**Arquivos.** Criar `src-tauri/src/design_systems/shadcn_theme/saved.rs` e `src/design-system/SavedThemes.tsx`. Alterar o motor, a galeria, o diálogo, IPC e `tests/studio/shadcn-canvas.spec.mjs`.

**Interface.** `list_saved_shadcn_themes()` e `update_saved_shadcn_themes({ revision, operation })` retornam `SavedThemeCatalog`. Operações `saveCopy`, `rename`, `favorite` e `delete`. Proposta de arquivo por repositório em `.figmify/shadcn-themes.json`, versão 1. Identificar entradas por ID estável e favoritos por origem e ID. Sem repositório, manter a coleção só na sessão.

- [x] Criar `saved_themes_are_project_scoped`. Salvar e reabrir preserva paleta dos dois modos, estilo, medidas, fonte e sombras. Cobrir nomes vazios e repetidos, troca de projeto, favorito de catálogo, exclusão cancelada, arquivo inválido, edição concorrente e falha de escrita.
- [x] Rodar Motor e Studio e confirmar a falta do catálogo persistente.
- [x] Gravar somente valores normalizados e metadados públicos necessários à reutilização. Excluir CSS original, URLs, comandos, caminhos, IDs de documentos, consentimentos e estado de sincronização. Conferir revisão, validar conteúdo ao ler, usar escrita atômica e preservar o arquivo inválido em caso de erro.
- [x] Identificar a gravação no projeto antes de salvar ou favoritar. Oferecer salvar cópia, renomear, filtrar favoritos e confirmar exclusão. Ao escolher um tema salvo, recalcular a proposta sobre o documento atual e preservar primitivas locais. Salvar ou favoritar não aplica o tema. Exibir duração da sessão quando temporário.
- [x] Repetir Motor e Studio. Conferir que a revisão do Canvas e o histórico não mudam ao salvar uma cópia. Atualizar `docs/temas-e-formulas.md` e registrar o formato e o escopo em `docs/product-decisions.md`.

## Entrega 4 — Componentes reais e validação

### 11. Conferir o resultado em React por solicitação

**Arquivos.** Criar `src/design-system/ThemeReactPreview.tsx`. Integrar com `src/design-system/useWorkbenchPreview.tsx`, `src/design-system/LiveComponentPreview.tsx`, o diálogo e `src-tauri/src/storybook/workbench_runner.mjs`. Testar em `tests/studio/live-react.mjs`, `tests/studio/component-catalog.spec.mjs` e no cenário de tema. Preservar o fluxo de aprovação de `src-tauri/src/storybook/preview.rs`.

**Interface.** `ThemePreviewOverrides` contém modo observado, valores CSS permitidos e identificador da revisão. Enviar opcionalmente no comando autenticado `figmify:inspector-update` para um documento isolado dedicado ao modal.

- [x] Criar `react_theme_preview_is_transient` usando `withReactPreview`. Um botão real consome a nova cor, mantém a altura definida pelo TSX e retorna ao normal após fechar. Testar recusa de aprovação, export ausente, HMR, troca de projeto e outra sessão de Code Connect montada.
- [x] Rodar React. Confirmar que o componente ainda não recebe o rascunho.
- [x] Manter “Canvas” como padrão. “React do projeto” exige ação explícita e aprovação existente quando aplicável. Oferecer componente instalado identificável. Montar com manifesto e providers atuais. Indicar indisponibilidade e preservar a amostra do Canvas quando a execução falhar. Não substituir um componente real por simulação rotulada como React.
- [x] Aplicar apenas valores normalizados em documento descartável após copiar o tema vigente. Validar origem, sessão e resposta atual. Incluir revisão na chave de remontagem e registrar funções injetadas na construção do runner. Preservar o tema, a rota e o foco da página. Descartar somente recursos do modal ao fechar e ignorar respostas tardias.
- [x] Repetir React e Editor. Verificar ausência de gravações e de alterações no inspetor compartilhado. Atualizar a seção de componentes reais no guia de uso.

### 12. Validar a jornada de ponta a ponta

**Arquivos.** Consolidar cobertura em `tests/shadcnTheme.test.mjs`, `tests/studio/shadcn-canvas.spec.mjs`, `tests/studio/component-catalog.spec.mjs` e nos módulos Rust acima. Atualizar `docs/testes-e-qualidade.md`, `docs/guia-de-uso.md`, `docs/temas-e-formulas.md`, `docs/product-decisions.md` e os mapas dos módulos alterados.

- [x] Automatizar a jornada `select_compare_customize_save_reopen` para ambas as bases. Abrir sem mudanças → escolher → comparar → ajustar contraste → personalizar → salvar cópia → revisar → aplicar → reabrir sem novas alterações. Repetir cancelando a revisão e confirmar zero mutações decorrentes do rascunho cancelado.
- [x] Executar Studio e React. Corrigir qualquer divergência entre prévia, revisão e aplicação. Conferir nos dois temas do editor a 1100 × 700 e 1440 × 900, com teclado e CSP de produção. Exigir foco visível, nenhum corte de ação essencial, nenhuma rolagem horizontal e nenhum erro de console ou violação de CSP.
- [x] Executar `pnpm test:ci`. Se o trabalho modificar templates ou geração web, incluir `pnpm test:template`. Se alterar o fluxo de navegador ou Fast Refresh, incluir as respectivas suítes. Registrar falhas pré-existentes separadamente, sem regenerar fixtures.
- [x] Em `pnpm tauri:dev`, conferir projetos descartáveis Radix e Base UI e um desenho importado sem biblioteca. Salvar, fechar e reabrir. Verificar os arquivos reais antes/depois, desfazer e refazer por documento, persistência de favoritos e preservação do código após desfazer no Canvas. Repetir sem repositório e sem iniciar o Workbench.
- [x] Conferir documentação, `git diff --check` e `git status --short`. Registrar resultados, limitações de compatibilidade e pendências de validação antes de declarar a entrega concluída.

## Validação final

- As 12 tarefas passaram por revisão independente. A revisão do conjunto encontrou divergências em escolhas explícitas de estilo, opacidade, coleções incompletas, histórico sem repositório, aliases e nomes de cores importadas, além de duas diferenças no simulador do Studio. A última correção compara as cores efetivas da paleta herdada pelo quadro, mesmo quando a cor armazenada da variável vinculada se mantém igual.
- Em `pnpm tauri:dev`, um roteiro temporário montou o diálogo real e usou os comandos nativos com projetos descartáveis Radix UI e Base UI. De Vega para Maia, o botão passou de 36 para 40 px e o raio de 8 para 14 px. Cancelar preservou a revisão do desenho. A sincronização alterou apenas os arquivos listados e desfazer no Canvas preservou o código. Após reiniciar o processo, o tema e o favorito reapareceram, sem novas alterações.
- Em um segundo percurso, selecionar Nova e Verde, corrigir o contraste, salvar uma cópia favorita e aplicar só ao Canvas preservou os arquivos de código. Ao reabrir e escolher Nova explicitamente para sincronizar, o arquivo de configuração recebeu o estilo correspondente à base. Sem repositório, a cópia ficou na sessão e desfazer e refazer recuperaram a cor esperada. Nenhum desses percursos iniciou o Workbench.
- A suíte `pnpm test:ci` passou com 214 testes Node, 788 cenários do Studio e 810 testes Rust, incluindo os dez testes de biblioteca executados separadamente. Após o ajuste final de aliases, as suítes Rust foram repetidas com sucesso. A verificação dos 133 comandos IPC, o Semgrep e a conferência de espaços no diff passaram. A inspeção visual cobriu 1100 × 700 e 1440 × 900 nos dois temas do editor. A prévia React foi validada com Vite no Studio.
- Para os limites do catálogo, da importação, da opacidade em desenhos antigos e da sincronização, consulte o [guia de temas](../../temas-e-formulas.md).
