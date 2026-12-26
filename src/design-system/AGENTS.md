# src/design-system — Code Connect, Perfis DS, Componentes e Tokens

Telas e diálogos responsáveis por configurar Design Systems em 3 camadas, vincular instâncias Figma a componentes reais do repositório, inspecionar componentes e exportar Design Tokens.

## Mapa do módulo

- [GroundingReport.tsx](GroundingReport.tsx) — resultado da análise de componentes, tokens e ícones do projeto.
- [CodeConnectView.tsx](CodeConnectView.tsx) e [useConnectPreview.tsx](useConnectPreview.tsx) — comparação visual lado a lado e sobreposição (onion-skin) entre camada Figma e instância React via Vite, edição de props/slots/notas e exportação de `figmify.connect.json`.
- [DesignSystemsDialog.tsx](DesignSystemsDialog.tsx) — gerenciamento de perfis multi-DS (criar do zero, clonar, editar, importar `registry.json` shadcn, cadastrar componentes npm/locais e atalho para configurar tokens do perfil com o agente ACP).
- [DesignSystemPreview.tsx](DesignSystemPreview.tsx) — renderização de prévia simulada ou indisponível de componente no catálogo.
- [LiveComponentPreview.tsx](LiveComponentPreview.tsx) e [useWorkbenchPreview.tsx](useWorkbenchPreview.tsx) — host iframe da aplicação real via Vite e hook do ciclo de vida do inspetor visual React (`postMessage` autenticado por token de sessão, modos **Na página** / **Focar**, seletor de instâncias, picker de componentes no DOM e escala externa do viewport real).
- [ComponentExplorer.tsx](ComponentExplorer.tsx) — visão **Componentes React** do Code Connect: lista agrupada do perfil e do projeto, props, prévia simulada ou real com inspetor e atalhos para vincular, usar no agente e adicionar ao template.
- [ComponentCatalogView.tsx](ComponentCatalogView.tsx) e [ComponentTemplates.tsx](ComponentTemplates.tsx) — aba **Componentes** (**Registries**, **Templates** e **Skills e MCPs**, nessa ordem) e templates de JSX por repositório e perfil.
- [ShadcnRegistries.tsx](ShadcnRegistries.tsx) — registries do projeto, seleção de itens, revisão e instalação pela CLI. As telas ficam em [RegistryCatalog.tsx](RegistryCatalog.tsx) (busca e detalhe do item), [RegistryDirectory.tsx](RegistryDirectory.tsx) (escolha de registries) e [RegistryProject.tsx](RegistryProject.tsx) (inicialização, configuração e registry próprio). [registryUi.tsx](registryUi.tsx) reúne os estilos e as ações comuns com `AgentToolkit`.
- [ShadcnThemeDialog.tsx](ShadcnThemeDialog.tsx) — diálogo **Tema shadcn** com Temas prontos, Avançado, comparação do tema atual com a proposta, revisão e sincronização explícita com o código.
- [ThemeAdvanced.tsx](ThemeAdvanced.tsx) — grupos de edição do tema, medidas do modo Style, cores por modo, tipografia, acessibilidade, importação e código.
- [SavedThemes.tsx](SavedThemes.tsx) — aba **Meus temas**, com cópias da proposta, favoritos, renomeação e exclusão confirmada por projeto ou sessão.
- [ThemeGallery.tsx](ThemeGallery.tsx) — miniaturas da biblioteca, sugestões locais e presets oficiais verificados do shadcn/ui, com limites da adaptação ao kit.
- [useThemeDraft.ts](useThemeDraft.ts) e [themeDraft.ts](../lib/themeDraft.ts) — seleção e ajustes compartilhados pelas abas. Comparação e modo observado ficam fora da proposta enviada ao Rust.
- [ThemeReview.tsx](ThemeReview.tsx) — lista arquivos e diferenças de código, explica impedimentos e permite voltar à aplicação apenas no Canvas.
- [ThemeImport.tsx](ThemeImport.tsx) — revisão temporária da importação de CSS ou preset, mesclagem e substituição do rascunho.
- [ThemeCanvasPreview.tsx](ThemeCanvasPreview.tsx) — amostra do cartão, etiqueta, campo com foco e botões do Canvas com medidas do modo Style e cores do modo visualizado.
- [ThemeReactPreview.tsx](ThemeReactPreview.tsx) — prévia opcional de um export TSX instalado com os providers do perfil. Usa um iframe próprio do Workbench e envia apenas variáveis CSS normalizadas ao documento descartável, com uma revisão por amostra. Fechar o modal preserva o servidor e as outras prévias.
- [AgentToolkit.tsx](AgentToolkit.tsx) — skills e MCPs do perfil ativo: instalação confirmada, conexão por sessão e personalização do conjunto.
- [MetricComparison.tsx](MetricComparison.tsx) — medidas de tipografia, espaçamentos e raios agrupadas por propriedade e declaração no TSX.
- [ComponentStyleFix.tsx](ComponentStyleFix.tsx) — sugestão de variáveis CSS medidas na instância React, revisão da troca, aplicação direta no TSX e reversão do último ajuste.
- [LinkedStylesReport.tsx](LinkedStylesReport.tsx) e [linkedStyles.ts](../lib/linkedStyles.ts) — relatório dos vínculos salvos na página e em montagens isoladas via Vite, detecção de declarações compartilhadas e revisão do lote por arquivo.
- [PreviewContextForm.tsx](PreviewContextForm.tsx) e [previewContext.ts](../lib/previewContext.ts) — ordem e props JSON dos providers TSX das prévias isoladas por repositório e perfil.
- [StyleBatchReview.tsx](StyleBatchReview.tsx) — revisão das alterações do componente ativo, seleção parcial, bloqueio de prévia desatualizada e confirmação do lote.
- [ConnectColor.tsx](ConnectColor.tsx) — comparação de fundo, texto e borda com a instância React e vínculo do fundo com tokens do código.
- [TokensView.tsx](TokensView.tsx) — hub de gerenciamento de Design Tokens em **Canvas & IR → Tokens** (extração em 3 níveis: Variables com aliases/modes → Styles locais → valores observados das camadas), edição ao vivo de variáveis do `.fig` por modo (`COLOR`/`FLOAT`/`STRING`/`BOOLEAN`) com Undo/Redo, aviso de conversão de alias e indicador de reflexo pendente para o código, detecção estática do repositório, fluxo assistido por ACP (sugestão somente leitura no chat de `Canvas & IR`, ao lado, com diff revisável; configuração no projeto pelo chat de `Code`), edição de vínculos Figma → DS, gatilho **Tema shadcn**, exportação **shadcn / tweakcn (`@theme inline`)**, Tailwind v4 `@theme`, CSS e W3C DTCG e detector de drift.
- [FormulaEditor.tsx](FormulaEditor.tsx) e [ThemeStudio.tsx](ThemeStudio.tsx) — fórmulas de cor, OKLCH e relatório de contraste recebido do motor, com correções reversíveis por modo.
- [TokenSuggestions.tsx](TokenSuggestions.tsx) — revisão em lote dos vínculos que `suggestTokenMappings` propõe com os nomes do shadcn/ui. A lista de Tokens começa pelos usados nas telas (`inUse`, calculado no Rust) e sempre traz todos; só os formatos exportados mudam com `getDesignTokens(everything)`.

## Invariantes críticos

- **Semelhança fiel de snippets (`src/lib/componentSnippet.ts`):** a geração de imports nomeados/padrão, JSX e prioridade de props (`valor fixo > override > variante > padrão`) deve permanecer centralizada em [../lib/componentSnippet.ts](../lib/componentSnippet.ts) e validada por `tests/componentSnippet.test.mjs`.
- **Code Connect vive em Code:** mantenha o fluxo dentro da área **Code**, usando apenas componentes reais do repositório ou cadastrados no perfil ativo (sem reintroduzir catálogos de demonstração removidos como Banco Laranja).
- **Estilos:** em Code Connect, separe as cores e medidas observadas na instância React dos valores dos tokens do repositório. Reserve a simulação do perfil à visão **Componentes React** e aos templates, sempre rotulada.
- **Duas visões no Code Connect:** a comparação continua montada quando **Componentes React** está aberta (preserva rota e tema do app), e o explorador só monta quando visível. Entradas para um vínculo (inspetor, chat, contador da barra de Code) voltam a **Vínculos Figma**. Uma edição não salva só é descartada com confirmação ao vir do explorador, e fica no `App` (por repositório e perfil) enquanto a página do Code Connect está fechada.
- **Variantes em Code Connect:** a comparação usa uma variante por vez ([codeConnectVariants.ts](../lib/codeConnectVariants.ts)). A instância do app tem prioridade; a montagem isolada é o recurso quando nenhuma tem a aparência da variante, sempre rotulada **Isolado via Vite**.
- **Transparência no Workbench:** nunca adicione novos mocks estáticos em `DesignSystemPreview.tsx` para componentes customizados do repositório; indique explicitamente prévia real (Vite) vs. prévia simulada vs. indisponível. Ver [docs/storybook-workbench-preview.md](../../docs/storybook-workbench-preview.md).
- **Cadastrar ≠ instalar:** diálogos de criação de perfil e cadastro de componente npm nunca disparam instalações de pacote. Em **Registries** e **Skills e MCPs**, toda execução parte de um clique que mostra antes o que será feito.
- **Código de registry é texto:** o catálogo mostra código e instruções de terceiros sem interpretar HTML nem executar nada. Consultas à rede só partem de um clique.

## Validação e skill

Use [`design-system-and-shadcn-toolkit`](../../.agents/skills/design-system-and-shadcn-toolkit/SKILL.md) ao mexer em registries, perfis ou toolkit.

```bash
pnpm test
pnpm build
pnpm test:studio
```
