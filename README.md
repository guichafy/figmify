# FigForge Studio

Aplicativo desktop construído com **Tauri v2 (Rust + React 19 + TypeScript + Tailwind CSS v4)** para converter projetos Figma em código aderente a **múltiplos Design Systems** de forma 100% independente da API/Dev Mode da Figma — decodificando diretamente arquivos `.fig` (formato binário **Kiwi**) e payloads do clipboard da Figma, com experiência de canvas estilo Figma Dev Mode, **Local Code Connect visual lado a lado**, **Storybook Híbrido / Workbench** e geração de código via **Agent Client Protocol (ACP v1)** conectado ao **Devin CLI (`devin acp`)**.

## Do pedido à tela

O aplicativo abre no **Agent**. Escolha o repositório na barra superior, selecione o Design System e abra um arquivo `.fig`. Para experimentar sem credenciais, ative **Simulador ACP Local** nas configurações e use o projeto LaranjaPay incluído.

1. Em **Criar no Figma**, peça “Crie uma tela de login”. O agente usa a ponte MCP para editar o Canvas do FigForge. A criação com `compose_frame` insere até 128 camadas em uma transação. Confira o resultado, desfaça ou refaça a operação e ajuste no Canvas. **Copiar para Figma** copia a seleção. **Salvar .fig** exporta o documento local. A integração não publica no Figma online.
2. Clique em **Implementar** para preparar um pedido em **Design para código** com a seleção atual. Revise o pedido antes de enviar. Também é possível iniciar pelo Inspector, Code Connect, Storybook ou Tokens. O agente recebe o perfil ativo, a IR da seleção anexada e as skills relevantes. Clique na linha de camadas e tokens para inspecionar o contexto. Desmarcar **Anexar** omite a seleção do prompt. O servidor MCP continua disponível se estiver habilitado.
3. Acompanhe as ferramentas, o plano, as solicitações de permissão e a resposta. Use **Enter** para enviar e **Shift+Enter** para uma nova linha. A aba **Código** apresenta os blocos retornados pelo agente. O agente pode editar o projeto sem incluir blocos na resposta.
4. Em **Preview**, confira a origem do resultado. O agente recebe um caminho exclusivo em `.figforge/preview-<id>.png` para uma captura a 1x da interface renderizada (até 8 MiB e 32 megapixels). Se não puder capturar, pode retornar uma aproximação HTML isolada e sem scripts. A lista de versões é temporária e separada por seleção. As capturas no repositório permanecem no disco. Ignore `.figforge/` no Git se não quiser versioná-las.
5. Para ver a aplicação real, inicie seu servidor e use **Local** com uma URL de loopback com porta, por exemplo `http://localhost:5173/checkout`. Use apenas servidores de confiança. O iframe roda scripts do projeto e pode ser bloqueado pelas políticas do servidor. Também é possível importar um PNG ou JPEG.
6. Em **Comparar**, alterne a opacidade ou use **Diferença**. Preto representa pixels iguais no tamanho exibido. Confira em 100% e observe avisos de redimensionamento. A referência é a renderização local do arquivo, sujeita à disponibilidade de fontes e assets. Compare também o comportamento responsivo e os estados do componente no projeto.

### Skills e revisão

O FigForge mantém verificações locais por repositório e Design System. Ao concluir uma execução real com seleção anexada, atividade de ferramentas ou escrita de arquivos e sem falhas de ferramentas reportadas, registra os sinais da auditoria da seleção. Sinais recorrentes reforçam verificações de mapeamentos, cores, tokens e layout em pedidos futuros. Isso mede recorrência e não certifica a qualidade do código.

Em **Comparar**, registrar **Layout**, **Tipografia** ou **Cor** salva uma preferência de revisão imediata e prepara uma correção no chat. A aba **Skills** permite inspecionar a origem, desativar ou excluir cada regra. Regras excluídas podem ser aprendidas novamente. O histórico guarda contagens, preferências e datas na pasta de dados locais do aplicativo em `dev.figforge.studio/skills-v1`. As instruções vêm de um catálogo controlado. O histórico de skills não armazena código, prompts ou imagens.

### Inspecionar a sessão do Devin

Em **Agent**, selecione o repositório e clique na faixa **Sessão ACP** abaixo da barra do agente. Use **Conectar agente** para consultar a sessão sem enviar um pedido. Depois de conectar, a faixa mostra o modelo informado pelo agente e, quando disponível, a porcentagem de contexto ocupada.

- **Opções da sessão** mostra a configuração atual e as alternativas que o agente anunciou. Expanda **Modelo** para buscar por nome ou ID. Modo do agente, raciocínio, velocidade e outras opções dependem da versão, da conta e do agente. O modo do agente é independente da escolha entre **Criar no Figma** e **Design para código**.
- **Janela de contexto** mostra uso e capacidade em tokens quando o ACP envia `usage_update`. Se houver apenas uma opção de tamanho, o painel mostra esse valor. Sem esses dados, o tamanho fica indisponível. Os tokens de entrada e saída da resposta aparecem separadamente na conversa, junto do modelo selecionado ao enviar e das skills do FigForge que entraram no pedido.
- **Recursos da sessão** reúne os comandos, skills por comando, plugins ativos e capacidades anunciadas. **Devin CLI local** consulta `devin skills list --json` e `devin mcp list --json` no diretório da sessão. Use **Atualizar** após mudar a configuração local. Uma skill listada pode nunca ter sido invocada. Um MCP habilitado pode estar indisponível. A consulta local fica desativada no Cloud, no simulador e em outros agentes.
- **FigForge** mostra as ferramentas oferecidas pelo MCP integrado e as verificações habilitadas no projeto. Gerencie essas verificações em **Skills**. O painel omite argumentos de servidores, URLs, variáveis de ambiente e credenciais do inventário.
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
- Rust (`cargo` / `rustc` 1.80+)
- Node.js 20+ e `pnpm`
- Opcional para geração real: `devin-cli` instalado e autenticado (`devin auth login` ou `WINDSURF_API_KEY`)

### Desenvolvimento, Testes e Build

```bash
pnpm install
pnpm tauri:dev

# TypeScript + build de produção do frontend
pnpm build

# Suíte de testes unitários Rust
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
