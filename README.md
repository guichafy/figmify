# <img src="src/assets/vibe-web.svg" width="36" height="36" align="center" alt=""> Vibe Web

No **Vibe Web**, abra ou crie um projeto para desenhar telas, importar arquivos `.fig`, associar camadas aos componentes do seu Design System e gerar código.

O aplicativo usa Tauri v2, Rust, React 19, TypeScript e Tailwind CSS v4. A leitura do formato Kiwi é local e dispensa a API do Figma. O Code Connect, o Storybook e a integração com o Devin CLI via ACP completam o fluxo.

A mudança de nome preserva o identificador do aplicativo, as preferências, os metadados dos documentos e os arquivos `figforge.connect.json` existentes.

## Abrir ou criar um projeto

O aplicativo desktop começa em **Projetos**. Use **Abrir projeto** e escolha uma pasta existente ou clique em um projeto recente. O Vibe Web carrega os arquivos `.fig` da raiz da pasta, identifica bibliotecas pelo sufixo `.ds.fig` e lê os perfis, vínculos e componentes do repositório. Se a pasta estiver vazia, crie um documento no Canvas ou use **Abrir .fig**.

Para **Criar projeto**, escolha uma das três opções, dê um nome ao projeto e indique onde criar a nova pasta.

- **Em branco** cria uma tela vazia para desktop, tablet ou celular.
- **Usar template** permite selecionar um Design System e conferir a prévia de Login, Painel ou Checkout. Os templates usam a cor da marca e os componentes disponíveis no perfil. Banco Laranja DS também oferece LaranjaPay e Acme Design System oferece Acme Checkout. Use **Gerenciar** para configurar um perfil. Para criar um template com um perfil específico de outro projeto, abra esse projeto antes de voltar a **Projetos**.
- **Importar do Figma** usa uma cópia local `.fig`. O arquivo original permanece intacto.

Clique em **Criar projeto** para abrir o Canvas. A nova pasta contém `Telas.fig`, o perfil escolhido em `.figforge/design-systems.json` e, nos exemplos com biblioteca, `Biblioteca.ds.fig`. Use **Salvar .fig** para gravar as alterações do documento. A lista de recentes guarda somente os caminhos neste computador. Remover um item da lista mantém a pasta no disco.

Na barra superior, **Projetos** permite trocar de projeto ou voltar ao editor. O botão com o ícone de repositório troca apenas a pasta de código e os perfis associados. **Abrir .fig** adiciona um arquivo ao espaço de trabalho atual e edita esse arquivo no próprio local.

## Criar e usar seus templates

Em **Projetos → Meus templates**, clique em **Criar template**. Você também pode começar em **Usar template → Criar template**. Dê um nome e escolha um Design System configurado. Cada perfil tem sua própria lista de templates. Perfis salvos com um template continuam disponíveis no criador mesmo depois de trocar de projeto.

- **Agente de código** · Descreva a tela e clique em **Gerar prévia**. O agente configurado recebe o pedido e o contexto do Design System em uma sessão separada, com um Canvas temporário. Revise as permissões solicitadas. Para experimentar sem credenciais, ative **Usar simulador local** em **Configurar agente**. Mantenha o servidor MCP habilitado.
- **Arquivo Figma** · Selecione uma cópia local `.fig`. A prévia mostra a primeira camada visível. O template inclui todas as páginas do arquivo e mantém o visual original. Vincular o perfil não converte automaticamente cores ou componentes.

Revise a prévia e clique em **Salvar template**. O template fica selecionado para criar um projeto imediatamente. Você também pode voltar a **Projetos** e escolher o item em **Meus templates** mais tarde. Em **Usar template**, a lista mostra apenas as opções do Design System escolhido.

O Vibe Web salva uma cópia do arquivo e a configuração do Design System neste computador. Alterações posteriores no perfil ou no arquivo original não afetam essa cópia. Cada projeto recebe uma cópia independente. A lixeira em **Meus templates** exclui somente o item da biblioteca local.

## Aparência

O Vibe Web abre em modo claro no primeiro uso. Use o sol ou a lua na barra superior para trocar de tema. A preferência fica salva neste computador. Os arquivos `.fig` mantêm suas próprias cores. Para alterar o tema de um frame, use **Mode** no Canvas.

## Do pedido à tela

Com o projeto aberto, selecione uma tela no Canvas e vá para **Agent**. Para experimentar sem credenciais, ative **Usar simulador local** nas configurações e crie um projeto com **Usar template → Banco Laranja DS → LaranjaPay**.

1. Em **Criar no Figma**, peça “Crie uma tela de login”. O agente usa a ponte MCP para editar o Canvas do Vibe Web. A criação com `compose_frame` insere até 128 camadas em uma transação. Confira o resultado, desfaça ou refaça a operação e ajuste no Canvas. **Copiar para Figma** copia a seleção. **Salvar .fig** exporta o documento local. A integração não publica no Figma online.
2. Clique em **Implementar** para preparar um pedido em **Design para código** com a seleção atual. Revise o pedido antes de enviar. Também é possível iniciar pelo Inspector, Code Connect, Storybook ou Tokens. O agente recebe o perfil ativo, a IR da seleção anexada e as skills relevantes. Clique na linha de camadas e tokens para inspecionar o contexto. Desmarcar **Anexar** omite a seleção do prompt. O servidor MCP continua disponível se estiver habilitado.
3. Acompanhe as ferramentas, o plano, as solicitações de permissão e a resposta. Para autorizar só a ação exibida, escolha **Permitir uma vez**. Use **Enter** para enviar e **Shift+Enter** para uma nova linha. A aba **Código** apresenta os blocos retornados pelo agente. O agente pode editar o projeto sem incluir blocos na resposta.
4. Em **Preview**, confira a origem do resultado. O agente recebe um caminho exclusivo em `.figforge/preview-<id>.png` para uma captura a 1x da interface renderizada (até 8 MiB e 32 megapixels). Se não puder capturar, pode retornar uma aproximação HTML isolada e sem scripts. A lista de versões é temporária e separada por seleção. As capturas no repositório permanecem no disco. Ignore `.figforge/` no Git se não quiser versioná-las.
5. Para ver a aplicação real, inicie seu servidor e use **Local** com uma URL de loopback com porta, por exemplo `http://localhost:5173/checkout`. Use apenas servidores de confiança. O iframe roda scripts do projeto e pode ser bloqueado pelas políticas do servidor. Também é possível importar um PNG ou JPEG.
6. Em **Comparar**, alterne a opacidade ou use **Diferença**. Preto representa pixels iguais no tamanho exibido. Confira em 100% e observe avisos de redimensionamento. A referência é a renderização local do arquivo, sujeita à disponibilidade de fontes e assets. Compare também o comportamento responsivo e os estados do componente no projeto.

### Copiar e colar entre o Figma e o Vibe Web no macOS

No Figma, selecione um frame ou uma camada e pressione **⌘C**. No Vibe Web, clique no Canvas e pressione **⌘V**, ou use **Colar do Figma** para escolher o nome da seleção. O Vibe Web cria um documento separado. Se estiver editando um texto, pressione **Esc** antes de copiar a camada.

Para enviar de volta, selecione a camada no Canvas do Vibe Web e use **⌘C** ou **Copiar p/ Figma**. Cole com **⌘V** no canvas do Figma. Para conferir o resultado, expanda o frame em **Layers** e selecione um texto para editar.

Para levar vários frames juntos, limpe o filtro de camadas e clique em **Copiar** ao lado do nome da página em **Layers**. O número indica quantos itens de nível superior serão copiados. Cole uma vez no Figma para manter a distância e o alinhamento entre os frames.

#### Colar usando apenas o arquivo de origem

1. Salve uma cópia local do projeto no Figma. No Vibe Web, abra **Colar do Figma**, clique em **Usar somente um .fig** e escolha a cópia.
2. Cole na janela de importação ou feche a janela e use **⌘V** no Canvas. A faixa superior mostra qual arquivo está ativo. Esse modo usa o conteúdo da seleção e procura as imagens ausentes exclusivamente no arquivo indicado, sem recorrer ao cache, a arquivos avulsos ou a outros documentos abertos.
3. Se faltarem imagens no arquivo escolhido, a importação é interrompida antes de criar o documento. Troque a origem e repita a colagem. Salve o documento importado para incorporar as imagens ao novo `.fig`.

A escolha vale para as próximas colagens nesta sessão até clicar em **Voltar ao automático**, trocar de projeto ou reiniciar o Vibe Web. A abertura normal de arquivos continua com a busca automática.

#### Busca automática

A integração com o Figma usa os dados da seleção e os arquivos `.fig` locais. O Vibe Web não consulta a API do Figma, não requer token e não lê nem grava cache de imagens. Quando a origem exclusiva está desativada, a busca automática lê diretamente os arquivos `.fig` abertos e confere cada imagem pelo conteúdo. Uma seleção anterior, uma alteração em memória ou um PNG avulso na mesma pasta não servem de fonte.

Se o aviso de imagens ausentes continuar, salve uma cópia local no Figma e clique em **Usar .fig de origem** no Vibe Web. Escolha o `.fig` que contém as imagens. O Vibe Web pode ler as imagens de variantes sem abrir outro documento nem alterar o original. Salve o documento recuperado para incorporar as imagens ao `.fig`. Uma referência sozinha não contém os pixels da imagem.

#### Imagens e componentes

Para substituir um preenchimento, selecione a camada no painel **Design** e use **Usar imagem** ou **Trocar imagem**. Escolha **Preencher** para cobrir a área ou **Ajustar** para mostrar a imagem inteira. As alterações aceitam desfazer e refazer.

Ao copiar uma instância com seu conjunto de variantes disponível no Vibe Web, o conjunto acompanha a seleção no canvas interno do Figma. Use os seletores de variante no painel **Design**. O conjunto também volta com a instância para o Vibe Web. Isso mantém as opções locais sem publicar uma biblioteca na conta do Figma. O Figma pode oferecer **Restore Component** para colocar o mestre no canvas. Quando o conjunto está ausente ou a estrutura dos filhos diverge do mestre, o Vibe Web conserva as camadas como frames editáveis com a referência de origem. Se você usar **Create component** no Figma, o novo componente mestre tem prioridade sobre a referência anterior.

O Vibe Web mantém os textos editáveis e reaproveita os glifos originais quando o texto e suas métricas são preservados. Quando precisa recalculá-los, usa a [Inter 3.19](https://github.com/rsms/inter/releases/tag/v3.19) incluída no aplicativo sob a [licença SIL Open Font License](src-tauri/fonts/Inter-LICENSE.txt). Outras fontes e quebras automáticas de linha podem ter diferenças visuais.

### Conectar o projeto ao Storybook

Selecione a pasta do projeto e inicie o Storybook. Na aba **Storybook**, cole a URL do servidor ou o link de uma story e clique em **Conectar**. Em **Componentes**, use **Ver story** para abrir a versão publicada de um componente identificado no repositório. O **Code Connect** usa o ID da story encontrada no catálogo.

Se o Storybook restringir a exibição dentro do aplicativo, clique em **Abrir no navegador**. Para comparar lado a lado no app, use o **Workbench** ou conecte a publicação estática do Storybook servida por HTTP com permissão para incorporar a prévia.

Ao trocar de repositório, o Vibe Web desconecta o Storybook anterior e carrega os perfis e vínculos do novo projeto. Arquivos de design abertos continuam no espaço de trabalho.

### Skills e revisão

O Vibe Web mantém verificações locais por repositório e Design System. Ao concluir uma execução real com seleção anexada, atividade de ferramentas ou escrita de arquivos e sem falhas de ferramentas reportadas, registra os sinais da auditoria da seleção. Sinais recorrentes reforçam verificações de mapeamentos, cores, tokens e layout em pedidos futuros. Isso mede recorrência e não certifica a qualidade do código.

Em **Comparar**, registrar **Layout**, **Tipografia** ou **Cor** salva uma preferência de revisão imediata e prepara uma correção no chat. A aba **Skills** permite inspecionar a origem, desativar ou excluir cada regra. Regras excluídas podem ser aprendidas novamente. O histórico guarda contagens, preferências e datas na pasta de dados locais do aplicativo em `dev.figforge.studio/skills-v1`. As instruções vêm de um catálogo controlado. O histórico de skills não armazena código, prompts ou imagens.

### Inspecionar a sessão do Devin

Em **Agent**, selecione o repositório e clique na faixa **Sessão ACP** abaixo da barra do agente. Use **Conectar agente** para consultar a sessão sem enviar um pedido. Depois de conectar, a faixa mostra o modelo informado pelo agente e, quando disponível, a porcentagem de contexto ocupada.

- **Opções da sessão** mostra a configuração atual e as alternativas que o agente anunciou. Expanda **Modelo** para buscar por nome ou ID. Modo do agente, raciocínio, velocidade e outras opções dependem da versão, da conta e do agente. O modo do agente é independente da escolha entre **Criar no Figma** e **Design para código**.
- **Janela de contexto** mostra uso e capacidade em tokens quando o ACP envia `usage_update`. Se houver apenas uma opção de tamanho, o painel mostra esse valor. Sem esses dados, o tamanho fica indisponível. Os tokens de entrada e saída da resposta aparecem separadamente na conversa, junto do modelo selecionado ao enviar e das skills do Vibe Web que entraram no pedido.
- **Recursos da sessão** reúne os comandos, skills por comando, plugins ativos e capacidades anunciadas. **Devin CLI local** consulta `devin skills list --json` e `devin mcp list --json` no diretório da sessão. Use **Atualizar** após mudar a configuração local. Uma skill listada pode nunca ter sido invocada. Um MCP habilitado pode estar indisponível. A consulta local fica desativada no Cloud, no simulador e em outros agentes.
- **Vibe Web** mostra as ferramentas oferecidas pelo MCP integrado e as verificações habilitadas no projeto. Gerencie essas verificações em **Skills**. O painel omite argumentos de servidores, URLs, variáveis de ambiente e credenciais do inventário.
- **Conexão** distingue o modelo solicitado do modelo confirmado pela sessão. Em **Configurar**, o campo **Modelo solicitado** sugere IDs anunciados pela conexão atual. Salvar desconecta o agente. Reconecte para verificar como o CLI resolveu a solicitação. No Devin Cloud, as opções locais de modelo e tipo de agente são ignoradas.

### Conexão e limites

O padrão é `devin acp`. As configurações aceitam outro executável e argumentos compatíveis com ACP v1 via stdio. O simulador oferece modelos editáveis de exemplo e uma prévia HTML/TSX limitada a 128 camadas, com suporte parcial a imagens e efeitos. Não executa inferência nem alimenta o aprendizado automático.

A ponte ao vivo só permite edição durante uma execução de design. Os callbacks ACP de escrita são bloqueados nesse modo. Em código, os callbacks ficam restritos ao repositório e o MCP permite apenas leitura. Essas restrições não isolam o processo do agente nem ferramentas externas que ele controla. Revise as permissões do CLI e do repositório. O parser funciona offline, mas um agente conectado pode enviar o contexto ao provedor.

## Arquitetura & Funcionalidades

- **Parser Offline `.fig` & Clipboard Kiwi (`src-tauri/src/figma/`)**
  - Decodificador dinâmico em Rust puro para o schema binário **Kiwi** (varint, ZigZag, float32 rotacionado de Evan Wallace, structs, messages, enums) + descompressão automática **Zstd / raw DEFLATE / Zlib**.
  - Suporta múltiplos `.fig` simultâneos no mesmo workspace (ex.: `DesignSystem.fig` + `Screens.fig`) com resolução cruzada local de instâncias por `componentKey` e nome canônico, além de colar direto da Figma (`Cmd+V` com `<!--(figma)...(/figma)-->`).
- **Canvas & IR estilo Figma Dev Mode (`src/components/CanvasViewport.tsx`, `InspectorPanel.tsx`, `LayerTree.tsx`)**
  - Canvas infinito 2D com cursores dedicados (`V` Select, `H`/Espaço Hand Pan, `M`/Alt Redlines de distância em `#FF3366`, `Z` Zoom no cursor), réguas de pixels (`Shift+R`), alças de seleção nítidas, breadcrumb clicável e sincronia bidirecional de hover com a árvore de camadas.
  - O Canvas abre com os mapeamentos ocultos. Para exibir os vínculos do Code Connect sobre o design, clique na porcentagem de cobertura do DS, use o ícone de olho ou pressione `Shift+O`.
  - Inspetor lateral com abas **`Inspect`**, **`Design`** e **`IR & Audit`**, Box Model visual do Auto Layout, swatches de cores/tokens e snippets adaptados à stack (`CSS`, `TSX` ou `Tailwind`).
- **Multi-Design System em 3 Camadas (`src-tauri/src/design_systems/`)**
  - Separa **1. Design System (Marca/Visual)**, **2. Arquitetura/Spec** (`proprietary-ds`, `material-design`, `shadcn-registry`, `npm-package`, `local-custom`) e **3. Primitivos Headless** (`proprietary`, `material-ui`, `radix-ui`, `base-ui`, `react-aria`, `native`).
  - Presets prontos: **Banco Laranja DS** (stack proprietária independente sem Tailwind/shadcn), **Material Design 3 (Google / MUI)**, **Cupertino UI** (`shadcn-registry` + `base-ui`), **shadcn/ui (Default)** (`shadcn-registry` + `radix-ui`) e **Acme DS**, além de suporte a criar/clonar N Design Systems customizados e importar `registry.json` / detectar `components.json`.
- **Code Connect Visual Lado a Lado (`src/components/CodeConnectView.tsx`)**
  - Comparação visual **Figma (`.fig`) vs. Design System (React / Storybook)** em modo **Lado a Lado** ou **Sobreposição (Onion-Skin)**, diagnóstico claro de pendências/ausências no repositório, auto-descoberta e atalho direto para criar componentes ausentes via Devin (ACP).
- **Storybook Híbrido & Workbench (`src-tauri/src/storybook/`)**
  - Conecta em Storybooks existentes (`index.json`/`stories.json` + iframe) e oferece Workbench embutido escaneando `.tsx` + interfaces `*Props` para repositórios sem Storybook.
- **Design Tokens (W3C DTCG) & Detector de Drift (`src-tauri/src/figma/tokens.rs`)**
  - Exporta **W3C DTCG JSON**, **CSS Custom Properties** e **Tailwind v4 `@theme`**, sinalizando cores hardcoded sem vínculo com tokens.
- **ACP e servidor MCP próprio** (`src-tauri/src/acp/`, `src-tauri/src/mcp_server/`)
  - O cliente conecta o servidor `figforge-design-studio` por `session/new.mcpServers`. A ponte ao vivo anuncia 24 ferramentas, incluindo `get_implementation_context` paginado, `get_image_asset`, `get_project_skills` e `compose_frame`. Sem ponte, o snapshot do desktop fornece 11 ferramentas de leitura.
  - O cliente acompanha streaming, permissões, cancelamento e atividade da execução. A aba de eventos mostra metadados de transporte.

## Como executar

### Pré-requisitos
- Rust estável com `cargo` e `rustc`
- Node.js 20+ e `pnpm`
- Opcional para geração real: `devin-cli` instalado e autenticado (`devin auth login` ou `WINDSURF_API_KEY`)

### Desenvolvimento, Testes e Build

```bash
pnpm install
pnpm tauri:dev

# TypeScript + build de produção do frontend
pnpm build

# Recriar os ícones do aplicativo após editar src/assets/vibe-web.svg
pnpm icons

# Suíte Rust com arquivos sintéticos
pnpm test:rust

# Inclui os testes que precisam de acesso ao loopback local
cargo test --manifest-path src-tauri/Cargo.toml --lib -- --include-ignored

# Opcional, com Devin CLI autenticado. Abre uma sessão em pasta temporária
# e consulta os inventários locais sem enviar um prompt.
cargo test --manifest-path src-tauri/Cargo.toml --test devin_acp -- --ignored --nocapture

# Testes da conversa, da sessão ACP e do preview (Node.js 22.6+)
pnpm test:agent

# Build desktop nativo
pnpm tauri:build
```

### Testes automatizados

Na raiz do repositório, use Node.js 24, pnpm e Rust estável. Na primeira execução, instale o Chromium usado pelo Playwright. O comando completo é o mesmo do [GitHub Actions](.github/workflows/tests.yml).

```bash
pnpm install --frozen-lockfile
pnpm exec playwright install --only-shell chromium
pnpm test:ci
```

A suíte roda sem Figma Desktop, arquivos privados, credenciais do Devin ou um Storybook já em execução. Os testes de integração usam somente conexões locais. O fluxo do GitHub Actions roda em pull requests, em pushes para `main` e por acionamento manual.

| Comando | Cobertura |
| --- | --- |
| `pnpm test` | Testes Node.js do frontend |
| `pnpm test:rust` | Rust e integrações com os arquivos de referência |
| `pnpm test:figma` | Apenas o ciclo de salvar e reabrir, a recuperação de imagens e a importação do HTML da seleção |
| `pnpm test:storybook` | Compilação do Storybook, associação de componentes no Rust e comparação visual no Chromium |
| `pnpm test:ci` | Todos os itens acima, build do frontend e testes locais da ponte MCP |

Os [arquivos de referência](src-tauri/tests/fixtures/figma) são sintéticos e ficam no repositório. O arquivo LaranjaPay tem três páginas, 117 camadas e uma imagem. A seleção `.fig` conserva apenas a referência à imagem. O HTML contém os três frames e a imagem incorporada. Os testes gravam cópias em uma pasta temporária e mantêm os originais intactos.

O [Storybook de testes](tests/storybook) roda em `127.0.0.1` com porta dinâmica. O navegador abre as URLs identificadas pelo catálogo do Vibe Web, verifica os elementos e compara o botão Acme e o cartão de indicadores Banco Laranja com as [imagens aprovadas](tests/storybook/snapshots). Falhas visuais ficam em `test-results/storybook/` e são disponibilizadas por sete dias nos artefatos do fluxo. A referência usa Chromium no macOS com a fonte Inter incluída no projeto.

#### Manutenção das referências

Somente para uma mudança intencional nos exemplos, regenere as referências correspondentes e revise as diferenças antes de versionar. A execução normal nunca atualiza as referências.

```bash
# Recriar arquivos sintéticos com metadados fixos
pnpm fixtures:figma
pnpm test:figma

# Atualizar e conferir capturas do Storybook
pnpm build:storybook
pnpm exec playwright test --config tests/storybook/playwright.config.mjs --update-snapshots
pnpm test:storybook
```

### Compatibilidade com arquivos reais do Figma e o Primer React

Com os arquivos nas pastas indicadas abaixo, basta um comando na raiz do projeto.

```bash
pnpm test:compat
```

O comando executa os três testes do Figma e o teste do [Storybook do Primer React](https://primer.github.io/react/storybook/). O Cargo continua após falhas em qualquer grupo e devolve um código de saída diferente de zero se algum teste falhar. Essa execução é opcional e fica fora de `pnpm test:ci` e do GitHub Actions.

| Entrada | Valor padrão |
| --- | --- |
| Projeto original e fonte das imagens | `~/VibeWeb-Compat-Figma/Travel Website Landing Page (Community).fig` |
| Seleção do mesmo projeto com referências a imagens ausentes | `~/VibeWeb-Compat-Figma/selecao.fig` |
| HTML nativo da seleção | `~/VibeWeb-Compat-Figma/selecao.clipboard.html` |
| Código do [Primer React](https://github.com/primer/react/tree/dbfcfef30f410455fb689f9b5d9359fa9f03007e/packages/react) | `~/VibeWeb-Compat-Storybook/primer-react/packages/react` |
| Storybook publicado | `https://primer.github.io/react/storybook` |

Na tabela, `~` representa a pasta pessoal do usuário. O script reutiliza os arquivos locais sem modificá-los. O teste do Storybook requer internet e consulta a publicação atual, que pode mudar independentemente da cópia local. O Figma pode ficar fechado.

Para repetir os quatro testes durante o desenvolvimento, use `pnpm test:compat:watch`. O [modo de monitoramento do Node.js 24](https://nodejs.org/download/release/latest-v24.x/docs/api/cli.html#--watch-path) funciona no macOS e no Windows. Ele executa a suíte ao iniciar e a repete após mudanças em `src-tauri/src`, `src-tauri/tests` ou `scripts/compat.mjs`. Encerre com `Ctrl+C`.

As variáveis de ambiente abaixo têm prioridade sobre os padrões, inclusive nos comandos individuais. Ao trocar `VIBE_WEB_FIG`, esse arquivo também fornece as imagens, a menos que você defina `VIBE_WEB_SOURCE_FIG` separadamente.

#### Executar somente a compatibilidade com o Figma

Os [testes de compatibilidade](src-tauri/tests/figma_compat.rs) usam arquivos fornecidos por você. Mantenha-os fora do repositório. Use caminhos absolutos e escolha os casos que correspondem aos arquivos disponíveis.

| Verificação | Entradas necessárias |
| --- | --- |
| `external_fig_round_trip` | `VIBE_WEB_FIG` aponta para uma cópia local exportada pelo Figma. |
| `local_fig_image_recovery` | `VIBE_WEB_SELECTION_FIG` aponta para uma seleção salva como `.fig` com imagens ausentes. `VIBE_WEB_SOURCE_FIG` aponta para o arquivo original que contém essas imagens. |
| `external_clipboard` | `VIBE_WEB_CLIPBOARD` aponta para um arquivo com o HTML da seleção copiada no Figma, incluindo o conteúdo de `data-buffer`. |

```bash
# Conferir apenas a reabertura de um arquivo
export VIBE_WEB_FIG="/caminho/para/design.fig"
pnpm test:compat:figma external_fig_round_trip

# Conferir os três casos
export VIBE_WEB_SELECTION_FIG="/caminho/para/selecao-sem-imagens.fig"
export VIBE_WEB_SOURCE_FIG="/caminho/para/origem-com-imagens.fig"
export VIBE_WEB_CLIPBOARD="/caminho/para/selecao.clipboard.html"
pnpm test:compat:figma
```

A execução explícita falha com uma mensagem indicando qualquer entrada obrigatória ausente. Os exemplos sintéticos nunca são usados como substitutos. Cada teste lê os arquivos locais e cria os arquivos de saída em uma pasta temporária.

#### Executar somente a compatibilidade com um Storybook externo

Use o projeto React que gerou o Storybook e mantenha o servidor acessível. O teste verifica se o catálogo associa um componente exportado de um arquivo `.tsx` a uma story e se o HTML correspondente contém a raiz do Storybook. A comparação visual automática usa apenas os componentes controlados do projeto.

```bash
export VIBE_WEB_REPO="/caminho/para/projeto-react"
export VIBE_WEB_STORYBOOK="http://localhost:6006"
pnpm test:compat:storybook
```
