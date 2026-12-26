# Memória do projeto: prévia de componentes no Storybook / Workbench

Registro de contexto, erros evitados e direção arquitetural adotada em dezembro de 2026 para o Workbench da aba **Storybook**.

> Registro histórico. A integração externa foi removida. Consulte o [guia atual dos componentes em Code](guia-de-uso.md#componentes-react-no-code-connect).

## A confusão original

Ao abrir um repositório React sem Storybook conectado (`Stories (0)`), a aba **Storybook → Componentes** listava todos os `.tsx` exportados do projeto (como `App`, `BenefitsSection`, `ChristmasScene`, `StatsSection`, `TextLayer`, `Button` e `StatusBadge`) junto com os itens padrão do perfil ativo (`MetricCard`, `TextField`) sob o único título **“Componentes do Design System”**.

Na área de prévia aconteciam quatro problemas:

1. **Componentes customizados e de página apareciam só como pílula `<Nome />`:** `DesignSystemPreview.tsx` não executa o código real do repositório. Ele tem apenas um renderizador simulado fixo para 7 padrões de nome (`segmented`, `button`/`btn`, `badge`/`pill`/`tag`/`chip`, `metric`/`card`/`kpi`, `field`/`input`, `quickaction`/`tile`, `alert`/`banner`). Tudo fora disso caía numa caixa vazia com `<App />` ou `<ChristmasScene />`, sem explicar o motivo.
2. **Até primitivos reais pareciam renderizados quando eram simulados:** `Button` e `StatusBadge` do repositório exibiam um mock genérico pintado com a cor do perfil ativo (ex.: Acme), dando a falsa impressão de que o Workbench estava renderizando o código TSX/CSS do projeto.
3. **Mistura de papéis na lista lateral:** `src/App.tsx` e seções específicas de página (`src/components/landing/*`) apareciam sob **“Componentes do Design System”** como se fossem primitivos reutilizáveis do DS.
4. **Story conectada ignorada na aba Componentes:** mesmo com um Storybook conectado, `StorybookView.tsx` fixava `preferStorybookIframe={false}` e não embutia a story vinculada no palco principal da aba `Componentes`.

## Por que montar componentes isoladamente falhou (lição aprendida)

Numa primeira tentativa de prévia real, montamos cada arquivo `.tsx` individualmente fora do `App` em uma página virtual isolada. Isso gerou bugs estruturais graves:

- **Componentes globais e dependentes de contexto quebram isolados:** componentes dependem de providers em `main.tsx` (Router, tema, estado global), do layout pai, do fundo da seção/hero e de props reais passadas pelo `App`.
- **Posicionamento absoluto e coordenadas de página viram artefatos soltos:** cenas e camadas posicionadas (como `ChristmasScene` com ornamentos/neve em `x: 1048, y: 207` ou `TextLayer` renderizado múltiplas vezes com props vindas do `App`) ficam soltas, fora de tela ou sem contexto quando arrancadas da árvore real.
- **Tentar adivinhar CSS, classes do `html`/`body` e props obrigatórias por heurística** produz resultados estranhos e frágeis.

## O que NÃO fazer

- **Não adicionar novos mocks estáticos em `DesignSystemPreview.tsx`** para tentar adivinhar seções, cenas ou páginas (`Section`, `Scene`, `Layer`, `App`, etc.).
- **Não tentar montar componentes arbitrários da aplicação isolados fora do `App` como modo padrão** — componentes reais precisam rodar dentro da aplicação real (ou em stories explícitas de um Storybook).
- **Não executar código do repositório silenciosamente** ao abrir a pasta ou listar arquivos. A descoberta continua 100% estática (`scoped_entry`).

## Caminho adotado (Frente C + App real com inspetor estilo React DevTools)

### 1. Frente C — Clareza de escopo, tela limpa e honestidade no Workbench

- **Separação na barra lateral:** distinguir **Design System** (componentes no `packageScope` do perfil ativo e itens `[Perfil]`) de **Componentes do projeto** (demais `.tsx` exportados do repositório, como `App` e seções de página), exibindo a contagem de instâncias vivas (`×N`) quando a prévia real está ativa.
- **Preservação do preview de Design System:** iniciar a prévia real para inspecionar componentes do projeto **não** altera automaticamente a exibição dos componentes de Design System (ex.: `Button`, `StatusBadge`); eles mantêm a prévia do Design System por padrão e oferecem um alternador explícito (`Design System` | `No app`) quando a pessoa quiser inspecioná-los no app vivo.
- **Tela simplificada focada no palco de prévia:** os antigos cards inferiores (`Props` e `JSX e código-fonte`) foram removidos para que o palco ocupe a altura principal:
  - **Ícone de Props (`Sliders`)** abre um modal com as props em execução no DOM, controles tipados e o JSX gerado.
  - **Ícone de Código (`FileCode2`)** leva direto para **Code → Arquivos** abrindo o arquivo do componente (expandindo a árvore para arquivos do repositório, exibindo o código-fonte de dependências em `node_modules` em modo somente leitura com proteção de symlink, ou exibindo o modelo do perfil quando o componente ainda não existe no disco).
- **Transparência no palco de prévia:** rotular explicitamente a origem:
  - **Prévia real (App + Inspetor React)** — aplicação real rodando via Vite com destaque visual da árvore React no DOM;
  - **Prévia real (Storybook)** — iframe real da story vinculada quando há Storybook conectado (corrigindo a aba `Componentes`);
  - **Prévia simulada** — aviso claro de que os 7 primitivos genéricos do Workbench não executam o código do repositório;
  - **Sem prévia estática** — explicação direta em vez de pílula muda, com ação imediata para iniciar a prévia real ou conectar um Storybook.

### 2. Frente A revisada — App real (Vite) + Inspetor React no DOM (estilo React DevTools)

- **Detecção 100% estática (`src-tauri/src/storybook/preview.rs`):** identifica projetos React + Vite com `index.html`, sem executar nada automaticamente.
- **Aprovação explícita com confiança persistida por hash:** exige confirmação na primeira execução (`Confiar e iniciar`), gravando apenas o hash SHA-256 do projeto e do fingerprint de `package.json` e de todos os nomes de `vite.config.*` que o Vite lê, presentes ou não (repede aprovação se um deles mudar ou aparecer).
- **Zero poluição no repositório alvo:** o runner Node + Vite e o manifesto de componentes ficam em diretório temporário fora do repositório. O servidor serve o **`index.html` e `src/main.tsx` reais do projeto** em `127.0.0.1` (porta efêmera) e registra em memória a identidade dos exports TSX do manifesto durante a transformação do Vite e injeta via `transformIndexHtml` um script inspetor virtual (`/@figmify-workbench/inspector.js`) cujo overlay vive em Shadow DOM isolado (zero interferência no CSS da aplicação).
- **Inspeção visual estilo React DevTools:**
  - Percorre a árvore de Fibers do React (`__reactContainer$` / `__reactFiber$`) diretamente no app rodando, preservando todos os providers globais, rotas, estilos, Tailwind, fontes e props reais.
  - Calcula a caixa envolvente real de todos os nós DOM visíveis pertencentes ao componente (incluindo filhos `position: absolute`, fragments e portals), rola até o componente e destaca visualmente no DOM com rótulo `<Componente /> · L×A`.
  - Suporta múltiplas instâncias (`1 / N` com navegação `‹ ›`), leitura das **props reais em execução no DOM**, modo **Inspecionar** (clicar em qualquer elemento da página para selecionar seu componente React na sidebar), alternância **Na página** vs. **Focar** (zoom enquadrando o componente no contexto real) e presets de viewport real (`1440`, `768`, `390`) escalados por fora do iframe para preservar media queries e `100vh`.
  - Cada instância é identificada pelo export que o Vite carregou. Enquanto um export do catálogo não foi registrado, vale o nome do componente. Depois disso, um componente de biblioteca com o mesmo nome não é confundido com ele. O arquivo que o React informa nunca é usado, porque é o que criou o elemento, e não o que define o componente.
  - Quando um componente não está montado na rota atual (`0` instâncias), avisa claramente e permite navegar no app vivo (o `MutationObserver` detecta automaticamente assim que o componente aparece no DOM).
- Em **Code Connect**, o inspetor identifica o export pelo arquivo, nome e tipo de exportação. A seleção automática considera as props visuais mapeadas. O inspetor mede os estilos computados da raiz e do texto visível e envia valores sRGB opacos. A interface descarta respostas de seleções anteriores e suspende a comparação quando a instância está ausente ou as props divergem.
- Na comparação do **Code Connect**, uma variante sem instância visível compatível também é montada isolada. Essa montagem fica no inspetor, sobre o app, enquanto a seleção, as props e o tema não mudam, e bloqueia cliques no app por baixo. Como o hot update não alcança esse documento, o runner avisa o inspetor a cada mudança de código-fonte e a montagem é refeita, mantendo o desenho anterior até a nova ficar pronta. A aba **Componentes** não usa montagem isolada.
- O runner informa ao Vite, na partida, os pacotes declarados e instalados que os componentes importam (`optimizeDeps.include`). Um pacote descoberto no meio da sessão deixaria duas cópias do React nas montagens isoladas.
- Em **Code Connect → Analisar todos**, cada vínculo salvo sem ocorrência visível compatível pode usar uma montagem temporária. O inspetor resolve o export pelo manifesto autenticado e carrega a entrada virtual processada pelo Vite do projeto em um iframe descartável. Até três montagens rodam em paralelo, com limite de cinco segundos por vínculo. O inspetor reaproveita os leitores de estilos e tokens da comparação na página e desmonta as raízes ao concluir ou cancelar.
- A montagem isolada herda as folhas de estilo e os atributos de tema da página, além das variáveis CSS e da tipografia em linha da raiz. O DOM é separado, mas a origem do Vite continua compartilhada. O componente pode executar efeitos e acessar recursos da aplicação. Os providers escolhidos em [Contexto das prévias](guia-de-uso.md#configurar-providers-e-contexto) são exports TSX do manifesto. O inspetor confere arquivo, nome e tipo de exportação, passa as props como dados e procura a raiz do componente dentro da árvore React. Essa separação evita medir o contêiner ou elementos irmãos dos providers. Rota e estado iniciais dependem dos providers configurados. Em caso de erro, o relatório indica a pendência e segue com os outros vínculos.
- **Segurança e ciclo de vida:** escuta somente em `127.0.0.1`, protege o manifesto e o `postMessage` com token de sessão, executa `node` diretamente sem shell em grupo de processos próprio e encerra automaticamente ao trocar de projeto/repositório ou sair do app.
