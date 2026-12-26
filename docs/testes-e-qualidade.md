# Testes, análise estática e compatibilidade

Guia completo das suítes automatizadas, manutenção de fixtures e snapshots, Semgrep e testes de compatibilidade com arquivos reais do Figma.

## Suíte automatizada de CI

Na raiz do repositório, use Node.js 24, `pnpm` e Rust estável. Na primeira execução, instale o Chromium usado pelo Playwright. O comando completo local é `pnpm test:ci`. No [GitHub Actions](../.github/workflows/tests.yml), o job `checks` roda a parte de interface (`check:harness`, `test` e `test:studio`), enquanto o job `rust` roda `test:rust` e os testes locais da ponte MCP em paralelo. O job `template` roda `pnpm test:template`, que usa a internet e fica fora de `pnpm test:ci`.

```bash
pnpm install --frozen-lockfile
pnpm exec playwright install --only-shell chromium
pnpm test:ci
```

A suíte roda sem Figma Desktop, arquivos privados ou credenciais de agentes. Os testes de integração usam somente conexões locais. O fluxo do GitHub Actions roda em pull requests, em pushes para `main` e por acionamento manual.

| Comando | Cobertura |
| --- | --- |
| `pnpm check:harness` | Integridade dos `AGENTS.md`, `CLAUDE.md`, skills em `.agents/skills/` (`.claude/skills`), `.agents/hooks.json`, scripts `pnpm`, paridade de comandos IPC e contagem de ferramentas MCP |
| `pnpm test` | Testes Node.js do frontend |
| `pnpm test:agent` | Testes da conversa, da sessão ACP e do preview (Node.js 22.6+) |
| `pnpm test:rust` | Rust e integrações com os arquivos de referência |
| `pnpm test:figma` | Apenas o ciclo de salvar e reabrir, a recuperação de imagens e a importação do HTML da seleção |
| `pnpm test:studio` | Build do frontend, navegação e protótipos no Chromium em 1100 × 700 e 1440 × 900, com IPC do Tauri simulado |
| `pnpm test:fast-refresh` | Teste opcional com npm, pnpm, registro de pacotes e Chromium. Configura projetos temporários com Vite 8 e 6, edita um componente React e verifica o DOM, a rolagem, a animação e o estado do componente |
| `pnpm test:template` | Teste opcional com npm, registro de pacotes e Chromium. Gera apps do shadcn/ui com Radix UI e com Base UI, de um perfil personalizado, com cores claras, com tokens exportados e com uma página por tela do design. Instala, compila e abre cada um em pastas com espaços no nome, algumas também com acentos, e com a porta 5173 ocupada. Confere os 20 componentes nas duas bases, testa caixas de seleção, interruptores, abas, seletores, diálogos, menus e dicas no Chromium e verifica o contraste, a marca, as respostas de exemplo, a ausência delas no build e o arquivo de travamento |
| `pnpm test:ci` | `check:harness`, `test`, `test:studio`, `test:rust` e testes locais da ponte MCP |
| `pnpm test:browser` | Testes opcionais com Chrome, servidor local temporário e DevTools MCP reais. Verificam navegação, comparação na origem com animações estabilizadas, restauração da página ao cancelar, suspensão de medições instáveis, prévias após edição pelo terminal, limpeza do perfil, recarga lenta e isolamento da referência 1× |

Os [testes do catálogo de contexto](../tests/contextCatalog.test.mjs) verificam categorias, busca, nomes repetidos e camadas internas. Os [cenários de chat com a biblioteca](../tests/studio/shadcn-canvas.spec.mjs) cobrem cancelamento no Canvas, escolha pelo teclado em Code, identificação do anexo no pedido e retorno à posição de leitura em uma lista com mais de 300 ícones.

A jornada `select_compare_customize_save_reopen` em [shadcn-canvas.spec.mjs](../tests/studio/shadcn-canvas.spec.mjs) roda com os perfis Radix UI e Base UI. O teste compara Atual e Proposta, corrige o contraste do botão, personaliza a altura, salva uma cópia e revisa o resultado. Ao descartar, confere o estado do projeto e o catálogo de cópias. Ao aplicar, compara a entrada enviada com a prévia e reabre o tema sem novas alterações. Os dois tamanhos de janela usam a CSP de produção, com editor claro e escuro, foco por teclado e verificação de rolagem horizontal.

O [modelo do rascunho](../tests/shadcnTheme.test.mjs) é testado no Node. Os [testes de React](../tests/studio/component-catalog.spec.mjs) usam um app Vite temporário para conferir o componente instalado, os providers, o descarte da prévia e a atualização de exports. O IPC do Studio é simulado. Para validar a resolução de valores, o histórico e a escrita dos arquivos em diretórios temporários, execute `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib shadcn_theme`.

Os [testes do servidor local](../tests/studio/dev-server.spec.mjs) cobrem o aviso de porta ocupada em Code Connect, a conexão ao Vite externo, a desconexão, o cancelamento, a confirmação da substituição e a rejeição de uma tentativa desatualizada com IPC simulado. No macOS, a etapa de testes Rust com `--ignored` inicia instâncias reais do Vite em duas pastas temporárias e portas aleatórias. Verifica o isolamento por pasta, a ordenação por porta, a seleção por identificador, a resposta do Vite, PID, revisão e o bloqueio do projeto. O Playwright cobre a atualização ao voltar à janela, a seleção de uma porta alternativa, a lista vazia sem executar o script, a reconexão após reabrir o projeto ou trocar de PID, a recuperação de uma tentativa desatualizada e a pausa após desconexão manual. Também cobre a troca de projeto: o estado recomeça, e respostas atrasadas do projeto anterior são descartadas. Os [testes do agente](../tests/agent.test.mjs) verificam o isolamento da preferência por projeto e repositório e a recusa de outros endereços e scripts sem aprovação. Confere que desconectar e trocar de projeto preservam o processo e que o monitor detecta quando ele sai e outro processo ocupa a porta.

Os [testes do chat](../tests/studio/chat-history.spec.mjs) verificam o isolamento do histórico entre Canvas e Code, a retomada do rascunho ao sair dos painéis auxiliares, o cabeçalho em uma linha e o redimensionamento por mouse e teclado sem deslocar as abas de Code.

Os [testes de Rodar projeto](../tests/studio/run-project.spec.mjs) usam IPC simulado para cobrir o botão da barra superior: confirmação com os comandos exibidos, espera pelo agente, cancelamento em cada fase, troca de projeto durante o pedido, falhas, ambiente incompleto, sessão de Code preservada e largura mínima da janela. A abertura no Chrome real continua em `pnpm test:browser`.

Os [testes de projeto novo](../tests/studio/new-project.spec.mjs) cobrem, também com IPC simulado, a instalação em segundo plano e os cliques em **Rodar projeto** em cada momento dela, a área em que cada projeto abre, o envio bloqueado em **Code** e a confirmação ao trocar o Design System. Eles não instalam pacotes: isso fica com `pnpm test:template`.

Os [testes dos primeiros passos de um design importado](../tests/studio/design-start.spec.mjs) cobrem a escolha de páginas e cores, pular sem gravar, a recusa quando um arquivo mudou e a sequência de telas no agente: espera pela instalação, parada, falha e continuação. As regras da sequência têm [testes próprios](../tests/designStart.test.mjs). Em Rust, `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib design_start` confere os arquivos gravados nas três bases.

### Comandos Rust opcionais

```bash
# Inclui os testes que precisam de acesso ao loopback local
cargo test --manifest-path src-tauri/Cargo.toml --lib -- --include-ignored

# Opcional, com Devin CLI autenticado: abre uma sessão em pasta temporária
# e consulta os inventários locais sem enviar um prompt
cargo test --manifest-path src-tauri/Cargo.toml --test devin_acp -- --ignored --nocapture
```

## Espaço em disco, perfis Cargo e worktrees

O crate desktop [src-tauri/Cargo.toml](../src-tauri/Cargo.toml) usa `crate-type = ["rlib"]` (sem `staticlib`/`cdylib`, necessários apenas em builds mobile) e `debug = false` em `[profile.dev]` e `[profile.dev.package."*"]`. Isso reduz drasticamente o tamanho de `src-tauri/target/`, evita o vazamento de arquivos `.rcgu.o` no macOS com `split-debuginfo = "unpacked"` (Rust 1.88–1.100) e acelera compilações e testes.

Quando precisar depurar código Rust em LLDB ou exibir números de linha detalhados em um teste, sobrescreva apenas para a execução atual (as dependências externas continuam sem DWARF):

```bash
CARGO_PROFILE_DEV_DEBUG=2 cargo test --manifest-path src-tauri/Cargo.toml --locked --lib nome_do_teste
```

Para inspecionar e limpar `src-tauri/target/` (ou worktrees já integradas em `origin/main` e sem alterações locais):

```bash
pnpm clean:worktrees                          # simula e mostra o espaço recuperável
pnpm clean:worktrees -- --apply               # limpa target/ de worktrees já integradas
pnpm clean:worktrees -- --all-targets --apply # limpa target/ de todas as worktrees secundárias
pnpm clean:worktrees -- --remove-merged --apply # remove worktrees limpas já integradas na main
```

Ao trabalhar com várias worktrees em paralelo no macOS (APFS), recomenda-se manter o Rust atualizado (`rustup update stable`, `>= 1.101.0`) e usar `kache` como `RUSTC_WRAPPER` em `~/.cargo/config.toml` para deduplicar artefatos compilados via clones copy-on-write sem bloqueio entre worktrees.

## Referências sintéticas e manutenção

Os [arquivos de referência](../src-tauri/tests/fixtures/figma) são sintéticos e ficam no repositório. O arquivo LaranjaPay tem três páginas, 117 camadas e uma imagem. A seleção `.fig` conserva apenas a referência à imagem. O HTML contém os três frames e a imagem incorporada. Os testes gravam cópias em uma pasta temporária e mantêm os originais intactos.

Os cenários de [registries, skills e MCPs](../tests/studio/component-catalog.spec.mjs) verificam a escolha e a remoção de registries, a busca paginada, o detalhe, a revisão e a instalação de itens, a inicialização, o registry próprio, o cadastro de origens, a recuperação após erro de rede e o conjunto de cada Design System. Para rodar apenas esses cenários, use `pnpm build` e `pnpm exec playwright test --config tests/studio/playwright.config.mjs -g "shadcn|design system offers"`. Em Rust, `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib design_systems` troca o `npx` por um script e cobre perguntas sem resposta, instalação incompleta, revisão vencida, caminhos protegidos, tempo esgotado e skill diferente da conferida. Esses testes não usam a rede. `pnpm test:template` executa a CLI de verdade nos apps shadcn, em modo de simulação.

O [teste do catálogo](../tests/studio/component-catalog.spec.mjs) cobre a prévia Vite com IPC simulado, a montagem e a reabertura de templates, o vínculo de cores e a navegação entre Code Connect e Tokens. O cenário de comparação inicia o [app React temporário](../tests/studio/live-react.mjs) com o runner Vite de produção e verifica exports homônimos, variantes, alterações de CSS, gradientes, opacidade e desmontagem em ambas as resoluções. Os testes de correção usam IPC simulado para editar o TSX temporário e conferir cor, tamanho de fonte, altura de linha proporcional, padding, distância entre itens, raio e reversão no React via Vite. O teste de lote combina cores e medidas, verifica exclusão de tokens ambíguos, cancelamento, troca de tema, medidas relativas à fonte, seleção parcial e reversão integral. O relatório de vínculos é testado com seis vínculos e dois exports homônimos em arquivos distintos. A suíte cobre análise parcial, filtros, verificação antes de aplicar e reversão dos dois TSX. A análise isolada usa um export padrão fora da rota, uma variante ausente e um export que falha sem provider. Verifica props tipadas, CSS importado, tema ativo, cancelamento, limpeza das prévias, aplicação e reversão. O cenário com providers React exercita a ordem de tema, rota e estado, a persistência, o erro de contexto, a medição dentro de um contêiner, instâncias conflitantes e a revisão de tipografia e recuos. Os [testes de contexto](../tests/previewContext.test.mjs) verificam a identidade dos exports e a validação das props. Os [testes do relatório](../tests/linkedStyles.test.mjs) cobrem declarações compartilhadas e conflitos com variantes já corretas. Os [testes de medidas](../tests/connectMetrics.test.mjs) cobrem estilos mistos, eixos de Auto Layout, arredondamento e conflitos em declarações compartilhadas. Os [testes de Rust](../src-tauri/src/code_connect/styles.rs) exercitam a gravação real de literais e valores abreviados, a compatibilidade dos tokens, a rejeição integral de lotes inválidos, a restauração byte a byte de vários arquivos, falhas durante a escrita, a preservação de variantes e a recusa de alterações obsoletas ou por links simbólicos.

Somente para uma mudança intencional nos exemplos, regenere as referências correspondentes e revise as diferenças antes de versionar. A execução normal nunca atualiza as referências.

```bash
# Recriar arquivos sintéticos com metadados fixos
pnpm fixtures:figma
pnpm test:figma
```

## Análise estática com Semgrep

O workflow [semgrep.yml](../.github/workflows/semgrep.yml) roda em pull requests, na `main` e uma vez por semana. Ele tem duas partes:

- **Regras do projeto**, em [.semgrep/project.yml](../.semgrep/project.yml). `invoke`, `listen` ou `@tauri-apps/api/window` fora de `src/lib/tauri.ts`, `dangerouslySetInnerHTML` em `src/agent/` ou `src/design-system/`, `enum`/`namespace` nos módulos testados via `node --experimental-strip-types`, chamadas `reqwest`/`api.figma.com` em `src-tauri/src/figma/`, execução de processos em analisadores estáticos (`fast_refresh/config.rs`, `dev_server/detect.rs`, `dev_server/dependencies.rs`, `storybook/mod.rs`, `design_systems/tokens_scanner.rs`) e invocação de shell em runners nativos (`fast_refresh/`, `dev_server/runner.rs`, `design_systems/npx.rs`, `storybook/preview.rs`) derrubam o CI. `fs::write` e comandos Tauri sem `async` aparecem apenas como aviso, porque já existem no código.
- **Políticas da organização** no Semgrep AppSec Platform, com `semgrep ci`. Essa parte envia os achados e os dados do repositório para o semgrep.dev e exige o secret `SEMGREP_APP_TOKEN` no GitHub. Sem ele, como em pull requests de forks, o passo é pulado com um aviso.

Para rodar na sua máquina, com [uv](https://docs.astral.sh/uv/) instalado:

```bash
pnpm lint:semgrep   # regras do projeto que bloqueiam o CI
pnpm test:semgrep   # casos de teste das regras, em tests/semgrep/
```

## Compatibilidade com arquivos reais do Figma

Com os arquivos nas pastas indicadas abaixo, basta um comando na raiz do projeto:

```bash
pnpm test:compat
```

O comando executa os três testes do Figma. O Cargo continua após falhas em qualquer grupo e devolve um código de saída diferente de zero se algum teste falhar. Essa execução é opcional e fica fora de `pnpm test:ci` e do GitHub Actions.

| Entrada | Valor padrão |
| --- | --- |
| Projeto original e fonte das imagens | `~/Figmify-Compat-Figma/Travel Website Landing Page (Community).fig` |
| Seleção do mesmo projeto com referências a imagens ausentes | `~/Figmify-Compat-Figma/selecao.fig` |
| HTML nativo da seleção | `~/Figmify-Compat-Figma/selecao.clipboard.html` |

Na tabela, `~` representa a pasta pessoal do usuário. O script reutiliza os arquivos locais sem modificá-los. O Figma pode ficar fechado.

Para repetir os três testes durante o desenvolvimento, use `pnpm test:compat:watch`. O [modo de monitoramento do Node.js 24](https://nodejs.org/download/release/latest-v24.x/docs/api/cli.html#--watch-path) funciona no macOS e no Windows. Ele executa a suíte ao iniciar e a repete após mudanças em `src-tauri/src`, `src-tauri/tests` ou `scripts/compat.mjs`. Encerre com `Ctrl+C`.

As variáveis de ambiente abaixo têm prioridade sobre os padrões, inclusive nos comandos individuais. Ao trocar `FIGMIFY_FIG`, esse arquivo também fornece as imagens, a menos que você defina `FIGMIFY_SOURCE_FIG` separadamente.

### Executar somente a compatibilidade com o Figma

Os [testes de compatibilidade](../src-tauri/tests/figma_compat.rs) usam arquivos fornecidos por você. Mantenha-os fora do repositório. Use caminhos absolutos e escolha os casos que correspondem aos arquivos disponíveis.

| Verificação | Entradas necessárias |
| --- | --- |
| `external_fig_round_trip` | `FIGMIFY_FIG` aponta para uma cópia local exportada pelo Figma. |
| `local_fig_image_recovery` | `FIGMIFY_SELECTION_FIG` aponta para uma seleção salva como `.fig` com imagens ausentes. `FIGMIFY_SOURCE_FIG` aponta para o arquivo original que contém essas imagens. |
| `external_clipboard` | `FIGMIFY_CLIPBOARD` aponta para um arquivo com o HTML da seleção copiada no Figma, incluindo o conteúdo de `data-buffer`. |

```bash
# Conferir apenas a reabertura de um arquivo
export FIGMIFY_FIG="/caminho/para/design.fig"
pnpm test:compat:figma external_fig_round_trip

# Conferir os três casos
export FIGMIFY_SELECTION_FIG="/caminho/para/selecao-sem-imagens.fig"
export FIGMIFY_SOURCE_FIG="/caminho/para/origem-com-imagens.fig"
export FIGMIFY_CLIPBOARD="/caminho/para/selecao.clipboard.html"
pnpm test:compat:figma
```

A execução explícita falha com uma mensagem indicando qualquer entrada obrigatória ausente. Os exemplos sintéticos nunca são usados como substitutos. Cada teste lê os arquivos locais e cria os arquivos de saída em uma pasta temporária.

### Medir a importação de um template da Community

O comando abaixo percorre o caminho de quem importa um `.fig` da Community: cria o projeto, move uma camada e desfaz, gera o contexto do agente, monta a IR de cada tela, salva e reabre. Ele mede em vez de reprovar. O teste só falha se uma etapa der erro ou se salvar sem editar mudar a quantidade de camadas ou de imagens.

```bash
pnpm audit:template "/caminho/para/template.fig"
```

Aceita mais de um arquivo e mede um por vez. Funciona sem rede e não altera o original. A primeira execução compila o backend em modo `release`, porque os tempos do modo de desenvolvimento não servem de referência. O resumo sai em Markdown, e os dados completos ficam em `test-results/template-audit/`, que o Git ignora. Mantenha os arquivos `.fig` fora do repositório.

Ao medir de novo o mesmo arquivo, o resumo lista o que mudou nos números que não dependem da máquina, como instâncias vazias, vínculos e bytes por comando. Para avaliar uma correção, meça antes e depois dela.

| Medida | O que indica |
| --- | --- |
| Instâncias vazias | Ícones, botões e outros componentes que chegam sem camadas ao Canvas e à IR |
| Reabrir a cópia salva sem edições | Se os IDs das camadas e a ordem das variáveis se repetem entre leituras |
| Recursos presentes no arquivo de origem | Camadas do arquivo com espelhamento, arcos, estilos de texto compartilhados e mais de um preenchimento |
| Resposta de cada comando | Tamanho do estado que o backend envia à interface a cada edição |
| Pico de memória do percurso inteiro | Máximo do processo de teste, que mantém cópias extras do documento para comparar. Serve para comparar versões, não como o consumo do app |
| IR no pedido | A descrição pode ir **inteira** em Markdown, **compacta** com dicionários, **resumida** com as repetições agrupadas ou **parcial** com algumas camadas apenas contadas. Veja a [comparação do Dashboard](contexto-compacto.md#comparação-do-dashboard) |

Defina `FIGMIFY_AUDIT_SNAPSHOT` com um caminho para gravar também o estado completo enviado à interface. O percurso fica em [template_audit.rs](../src-tauri/src/workspace/template_audit.rs), e o resumo, em [audit-template.mjs](../scripts/audit-template.mjs).
