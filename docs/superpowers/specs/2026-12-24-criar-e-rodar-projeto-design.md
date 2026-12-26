# Criar e rodar um projeto web

- **Data:** 24/12/2026
- **Situação:** implementada em 25/12/2026, com [pendências](#pendências). Aprovada em 24/12/2026, com as recomendações. Ver o [plano](../plans/2026-12-24-criar-e-rodar-projeto.md).
- **Posição:** primeira de quatro entregas. As próximas são mocks, revisão de mudanças e simplificação.

O que está marcado com **(proposta)** foi sugerido por mim e aceito na aprovação.

## Intenção

O Figmify deve facilitar a criação e a modificação de projetos web NPM para dois públicos: devs frontend e designers ou PMs. Hoje **Criar projeto** grava `Telas.fig`, o perfil em `.figmify/design-systems.json` e, em um exemplo, `Biblioteca.ds.fig`. Não há `package.json`, então nada pode ser instalado, iniciado ou visualizado.

Depois desta entrega, criar um projeto resulta em um app que abre no **Navegador** com um clique, sem terminal e sem agente configurado.

## Objetivos

1. **Criar projeto** grava um app React + Vite + TypeScript executável junto com o design.
2. **Rodar projeto** instala o que falta, inicia o servidor e mostra o app.
3. O mesmo botão funciona em repositórios NPM existentes.
4. Problemas de ambiente aparecem com uma explicação e uma ação.
5. O projeto já traz a base dos mocks, para a segunda entrega não precisar migrá-lo.

## Fora do escopo

- Painel de cenários e geração de contratos pelo agente (entrega 2).
- Diff e reversão das edições do agente (entrega 3).
- Unificar o servidor de **Code** e o da prévia de **Componentes**, renomear áreas e criar o modo de detalhes (entrega 4).
- Converter automaticamente a tela do `.fig` em código. O app nasce com uma página inicial própria, e a tela é implementada em **Implementar**.
- Escolher outro framework na criação. Next.js, Vue e demais continuam aceitos ao abrir um repositório.
- Adicionar o app a uma pasta que só tem `.fig`, criar repositório Git e publicar o site.

## O que tornaria o resultado ruim

- O primeiro clique falhar por uma dependência que mudou depois do lançamento.
- O designer precisar interpretar um script, uma porta ou um PID para ver o app.
- O dev encontrar arquivos que só funcionam com o Figmify aberto.
- Gravar por cima de arquivos existentes.
- Executar código de um repositório externo sem confirmação.

## Caminhos considerados

| Caminho | Vantagem | Custo |
| --- | --- | --- |
| **Modelo embutido (escolhido por você)** | Resultado igual e testado, sem depender do agente | Atualizar as dependências do modelo a cada versão |
| Geradores oficiais | Sempre atuais | Dependem de rede e podem mudar sem aviso |
| Agente cria tudo | Adapta-se a qualquer pedido | Lento, variável e indisponível sem agente |

## Experiência

### Criar

O formulário continua com nome, local, Design System e tela inicial. Abaixo do botão aparece: “O Figmify cria um app React e instala as dependências. A instalação usa a internet.” Um **Ver detalhes** recolhido mostra tecnologias, gerenciador e pastas.

O projeto abre no Canvas, como hoje, e a instalação começa em segundo plano **(proposta)**. O app só abre quando a pessoa clica em **Rodar projeto**. Sem internet, a criação termina normalmente e a instalação pode ser repetida depois.

### Rodar

O botão fica na barra superior, visível em **Canvas & IR** e em **Code**.

| Estado | O que aparece | Ação |
| --- | --- | --- |
| Pronto para iniciar | **Rodar projeto** | Instala, se necessário, inicia e abre |
| Instalando | “Instalando dependências…” | Cancelar, Ver detalhes |
| Iniciando | “Iniciando o app…” | Cancelar, Ver detalhes |
| Rodando | **Ver app** | Reiniciar, Parar |
| Dependências mudaram | **Atualizar e rodar** | Mostra as bibliotecas novas e confirma |
| Falhou | Causa em linguagem comum | Tentar novamente, Ver detalhes |
| Sem app no projeto | O botão não aparece | O **Navegador** mostra “Esta pasta não tem um app web que o Figmify consiga iniciar. Crie um projeto novo ou abra a pasta de um app web.” |

- **Ver detalhes** abre a saída atual do servidor, que passa a incluir a instalação. Comando, porta e instâncias do Vite continuam ali.
- Ao ficar pronto, o app abre em **Code → Navegador**. Se a pessoa cancelar ou trocar de projeto durante a preparação, nada é aberto.
- Se o agente de **Code** estiver conectado ou em execução, o app abre em modo isolado e a conversa continua com o contexto. **Compartilhar com Code** fica como passo explícito. Sem sessão conectada, vale a escolha atual de compartilhamento. Se já houver uma aba, ela é reaproveitada.
- Instalação e agente de **Code** não rodam ao mesmo tempo, porque os dois podem alterar `node_modules` **(proposta)**. Com o agente em execução, a instalação espera. Durante a instalação, o envio em **Code** fica indisponível com o motivo à vista. O chat do **Canvas** continua livre. Iniciar e reiniciar o servidor continuam permitidos.
- Com vários scripts, vale o recomendado ou o último escolhido. A troca continua no seletor de **Code**.
- Se houver um Vite externo do mesmo projeto, valem as escolhas atuais: conectar ou encerrar e iniciar.

### Quando as dependências precisam ser instaladas

- Sem `node_modules`, a instalação é necessária.
- Com `node_modules` e sem registro do Figmify, o projeto conta como instalado. É o caso de repositórios que o dev já usa.
- O Figmify também reconhece instalações feitas no terminal ou pelo agente, consultando o estado que o próprio gerenciador mantém, quando existir.
- **Atualizar e rodar** só aparece quando uma dependência declarada está ausente ou não atende à versão pedida. Se não for possível verificar, o Figmify tenta iniciar e oferece a instalação se falhar.

### Página inicial do app

Mostra o nome do projeto, componentes do Design System e uma pequena lista carregada de `GET /api/exemplo` pelos mocks. Um texto curto indica o próximo passo: voltar ao Canvas e clicar em **Implementar**. É código comum, feito para ser substituído.

### Abrir um projeto existente

- Sem `.fig` e com um servidor detectado, o projeto abre em **Code**. Nos demais casos, abre no Canvas, como hoje.
- Em repositórios que o Figmify não criou, a primeira execução pede uma confirmação única, que cobre instalar e iniciar. O texto principal é “Este projeto vai executar código neste computador. Continue se você confia na origem.” Os comandos ficam visíveis logo abaixo.

### Verificação do ambiente

Acontece antes de instalar e ao clicar em **Rodar projeto**. A versão mínima do Node.js vale para projetos criados pelo Figmify. Em repositórios existentes, exige apenas que o Node.js exista e mostra a versão pedida pelo projeto se ele falhar.

| Falta | Mensagem | Ação |
| --- | --- | --- |
| Node.js ausente ou, em projeto criado pelo Figmify, antigo | “Para rodar projetos, instale o Node.js 22.12 ou mais recente.” | Abrir a página oficial, Verificar novamente |
| Gerenciador do repositório | Nome do gerenciador exigido pelo projeto | Abrir a página oficial, Verificar novamente |
| Google Chrome | “O app está rodando. Instale o Google Chrome para vê-lo aqui.” | Abrir a página oficial, Copiar endereço |

O Figmify não instala esses programas. A falta do agente não impede criar nem rodar.

## Projeto gerado

```text
meu-projeto/
├── Telas.fig
├── .figmify/design-systems.json
├── AGENTS.md              convenções para agentes e devs
├── README.md              como rodar sem o Figmify
├── api/openapi.yaml       contrato, com o exemplo
├── package.json
├── package-lock.json
├── index.html, vite.config.ts, tsconfig.json, .gitignore
└── src/
    ├── main.tsx, App.tsx
    ├── components/ui/     componentes do Design System
    ├── lib/
    ├── mocks/             respostas de exemplo
    └── styles/theme.css   tokens do perfil
```

- **Gerenciador:** npm, porque acompanha o Node.js **(proposta)**. As versões ficam travadas no `package-lock.json` do modelo.
- **Independência:** `npm install` e `npm run dev` funcionam sem o Figmify. O projeto não depende de pacotes do Figmify.
- **Nome:** o nome da pasta permanece como digitado. O `name` do `package.json` recebe uma versão válida para npm, com um valor padrão quando não sobrar nenhum caractere aceito.
- **`AGENTS.md`:** informa onde ficam componentes, tokens, contrato e mocks, para o agente configurado seguir a mesma estrutura.
- **`.gitignore`:** inclui `node_modules`, `dist`, `.env.local` e as prévias em `.figmify/`. O perfil continua versionável.
- **Fast Refresh:** o plugin já vem configurado.

### Design Systems

| Perfil | Base do app | Componentes |
| --- | --- | --- |
| Acme | Tailwind v4 | `Button`, `StatusBadge`, `MetricCard` e `TextField` |
| shadcn/ui | Tailwind v4 e Radix | `button`, `badge`, `card`, `input` e `alert` |
| Cupertino UI | Tailwind v4 e Base UI | `button`, `badge`, `card`, `input` e `segmented-control` |
| Material Design 3 | MUI, sem Tailwind | Os do pacote `@mui/material`, com tema do perfil |
| Personalizado | Material usa MUI; os demais, Tailwind v4 | Nenhum componente do perfil é inventado |

Todo import do catálogo e do Code Connect do perfil escolhido, quando for um dos incluídos, deve existir no projeto gerado, com as variantes e props descritas. `asChild` e `render` devem funcionar onde o perfil os promete.

Em um perfil personalizado, a página inicial usa HTML simples com o tema. Se o perfil citar imports ausentes, **Ver detalhes** lista o que falta. O Figmify não adiciona pacotes de terceiros por conta própria **(proposta)**.

**Trocar o Design System depois:** a barra superior lista todos os perfis, mas o app foi criado com a base de um deles. Ao escolher outro, o Figmify informa quantos componentes desse perfil faltam: “N componentes de X não existem neste projeto, e nada será convertido.” A pessoa pode continuar ou cancelar. Criar um perfil ou excluir o ativo também troca o perfil: nesses casos o gerenciador não pergunta, mas informa o que falta.

`theme.css` recebe a cor da marca, uma cor de texto legível sobre ela e os `referenceTokens` do perfil. No Material, a cor da marca também alimenta o tema do MUI. Nomes de variáveis e valores são validados antes de entrar no CSS, e um valor inválido é omitido. O `tokenConfig` do novo projeto aponta para esse arquivo.

### Base dos mocks

- A interceptação ocorre dentro da página e cobre `fetch` e `XMLHttpRequest`. Usa `@mswjs/interceptors`, confirmada em um experimento com Vite 8.
- **Por que não service worker:** em um teste com WKWebView, fora do Figmify, ele funcionou na página aberta diretamente, mas não assumiu um iframe como o da prévia de **Componentes**.
- **O que foi testado:** `fetch`, `XMLHttpRequest` e Axios funcionaram no Chrome aberto direto no servidor de desenvolvimento e na prévia de **Componentes**, com `base` `/` e `/loja/`. A prévia usou o executor real do Figmify, no Chrome e em um iframe dentro de um WKWebView. Sem os mocks, as mesmas chamadas foram à rede ou falharam. Na janela do Figmify, o **Navegador** e a prévia de **Componentes** também mostraram os dados de exemplo (25/12/2026).
- Um plugin do Vite insere os mocks no início do `head` e declara a biblioteca em `optimizeDeps.include`. Sem essa declaração, abrir o servidor e a prévia ao mesmo tempo às vezes impediu os mocks de carregar, e as chamadas foram à rede sem nenhuma mensagem do app: o console do navegador só mostrou um erro 504. Por isso, se os mocks não carregarem, o app avisa no console.
- Os mocks iniciam antes da primeira renderização, só em desenvolvimento, e ficam fora do build de produção.
- `VITE_API_MODE=mock` é o padrão em desenvolvimento. `real` desliga a interceptação.
- No modo `mock`, uma chamada a `/api` ou a outro endereço sem resposta definida falha com uma mensagem clara no console e não vai à rede. Toda chamada da mesma origem fora de `/api` passa, o que inclui o Vite e o inspetor de **Componentes**.
- A montagem isolada de **Analisar todos** usa uma entrada própria e não executa `src/main.tsx`, mas também recebe os mocks pelo plugin. **Limitação:** ali, um endereço relativo, como `/api/x`, falha com erro de URL inválida, mesmo quando a chamada deveria passar. Endereços completos funcionam, inclusive os da mesma origem montados com `window.origin`.
- Os dados de exemplo são fictícios.
- Chamadas feitas por servidor, WebSocket, EventSource e `XMLHttpRequest` síncrono não são cobertas e vão à rede.

## Confiança e segurança

Esta entrega muda contratos de [product-decisions.md](../../product-decisions.md) em dois pontos.

**1. Confirmação na primeira execução** (**Servidor local em Code** e **Catálogo e prévia de componentes**)

- **Alternativa A, manter como hoje:** o designer vê até duas confirmações com comandos para um código que o próprio Figmify gravou.
- **Alternativa B, recomendada:** um projeto recém-criado nasce aprovado para instalar, iniciar e abrir a prévia de **Componentes**. A aprovação usa os registros locais já existentes e cai quando os scripts ou a configuração verificados mudam. Repositórios externos continuam exigindo confirmação.

**2. Abertura do Chrome** (**Servidor local em Code**, que hoje preenche o endereço sem abrir)

- **Alternativa A, manter como hoje:** a pessoa roda o projeto e ainda precisa clicar em **Abrir no Navegador**.
- **Alternativa B, recomendada:** **Rodar projeto** abre o app, por ser um pedido explícito de vê-lo, e nunca encerra uma sessão conectada do agente. O controle de servidor em **Code** e a reconexão automática continuam sem abrir o Chrome.

Regras que valem em qualquer alternativa:

- A aprovação da instalação fica vinculada às dependências, aos scripts do `package.json`, ao arquivo de travamento e ao gerenciador. Se algo mudar, inclusive por ação do agente, o Figmify mostra o que mudou e pede confirmação.
- Em um projeto criado pelo Figmify, essa confirmação é escrita em linguagem comum, como “O projeto passou a usar 1 biblioteca: zod.”, e também renova a aprovação da prévia de **Componentes**, desde que `vite.config.ts` e `dev-mocks.ts` ainda sejam os originais.
- A primeira instalação do modelo desativa scripts de instalação. Em repositórios externos, vale o comportamento do gerenciador, sob confirmação.
- O executável vem do ambiente do usuário, nunca de dentro do repositório. Os argumentos são fixos e não passam por shell.
- A saída segue os limites e a ocultação de credenciais do servidor atual.
- Copiar um projeto criado para outra máquina ou pasta não leva a aprovação junto.

## Como se encaixa no código

- **Criação (`workspace/project.rs`):** grava o modelo depois do design. Se algo falhar, remove apenas os arquivos e as pastas vazias que criou. Hoje essa lista é fixa e precisa passar a registrar cada arquivo gravado.
- **Modelo:** arquivos-fonte versionados neste repositório e embutidos no binário. `node_modules` e `dist` do modelo nunca entram no Git.
- **Instalação (`dev_server/`):** nova etapa anterior ao início, cancelável, encerrada ao trocar de projeto ou sair do app. O estado `dependencies_installed` já existe e precisa também reconhecer dependências alteradas.
- **Aprovação:** reaproveita `dev-server-trust-v1.json` e `workbench-preview-trust-v1.json` e acrescenta `install-trust-v1.json`. Os três guardam apenas hashes e datas.
- **Interface:** `useDevServer` vive em `CodeWorkspace`. O estado precisa subir para a barra superior, com um único controlador.
- **Node.js:** a verificação deve usar o mesmo executável que rodará o projeto. A busca atual ordena versões do nvm como texto, o que coloca `v9` à frente de `v24`, e precisa ser corrigida.
- **Documentação:** atualizar `product-decisions.md`, `guia-de-uso.md`, `code-e-agente.md`, `testes-e-qualidade.md`, os `AGENTS.md` locais e o README, que hoje descreve o produto apenas como editor de `.fig` com geração de código.

## Verificação

| O que provar | Como |
| --- | --- |
| Arquivos locais e dependências declaradas cobrem os imports de cada perfil incluído | Teste Rust rápido, em `pnpm test:rust` |
| Imports, variantes e props do catálogo funcionam de fato | `pnpm test:template`: verificação de tipos de um arquivo que usa cada item |
| O arquivo de travamento atende macOS, Linux e Windows | `pnpm test:template`: conferência dos binários opcionais por plataforma |
| Rodar preserva a sessão conectada do agente | Playwright |
| Instalação feita no terminal é reconhecida | Teste Rust |
| Falha na criação remove só o que foi criado | Teste Rust com erro no meio da gravação |
| Nomes, tokens e cores maliciosos não viram código | Teste Rust com valores hostis |
| Estados do botão, abertura em Code e ambiente ausente | Playwright, com o IPC simulado |
| Uma dependência nova exige confirmação | Teste Rust e Playwright |
| Cada base instala, compila e inicia | Nova suíte `pnpm test:template`, com internet, em paralelo por perfil |
| Mocks funcionam no Chrome e na prévia de **Componentes** | A mesma suíte e uma conferência no app |
| O build não contém mocks | Busca pelo dado de exemplo em `dist/` |

A nova suíte fica fora de `pnpm test:ci`, como `test:fast-refresh`, e roda em um job próprio **(proposta)**.

## Critérios de aceite

1. Com Node.js, Chrome e internet, uma pessoa cria um projeto e vê o app sem usar o terminal nem ler um comando.
2. O mesmo projeto roda com `npm install` e `npm run dev` em outro computador.
3. Um repositório NPM clonado roda após uma única confirmação.
4. Sem internet, Node.js ou Chrome, a pessoa sabe o que falta e consegue tentar de novo.
5. Nenhum arquivo existente é substituído e nenhum processo iniciado pelo Figmify sobra ao sair.

## O que fica a critério de quem implementar

Divisão interna dos módulos, nomes de comandos e tipos, limites de tempo da instalação, aparência exata da página inicial e formato do registro da última instalação feita pelo Figmify.

## Pendências

- **Conferência com processos reais (25/12/2026):** feita chamando o código do backend, sem a janela do app, em macOS com Node.js 24.12, npm 11.6 e pnpm 12.15, antes das últimas correções da revisão.
  - Os quatro perfis criam o projeto, instalam, iniciam e respondem na página, sem deixar processos ao parar.
  - Cancelar em vários momentos da instalação não inicia nada, e reabrir depois de fechar no meio conclui a instalação.
  - Um projeto clonado, com npm ou pnpm, só roda depois da aprovação.
  - Sem rede, a instalação falha com aviso e funciona na tentativa seguinte, com rede.
- **Conferência na janela do app (25/12/2026):** feita pelos botões, em uma cópia de teste no macOS, com os perfis Acme e Material.
  - **Criar projeto** instala sozinho. **Rodar projeto** não pergunta nada e abre o app no **Navegador** com os dados de exemplo. **Parar** libera a porta, e a aba volta a funcionar ao rodar de novo.
  - A sessão de Code, com o simulador local, continua a mesma ao parar e rodar pelo Canvas.
  - A prévia de **Componentes** mostra o app com os dados de exemplo.
  - Um projeto clonado pede uma única confirmação, com os dois comandos. Cancelar não executa nada, e confirmar não altera o `package-lock.json`.
  - Trocar de projeto encerra o servidor e a prévia do anterior. Fechar a janela não deixa processos.
  - Sem `.fig`, o projeto abre em **Code** com o cartão do app. Sem app web, o botão não aparece.
- **Defeitos encontrados na janela e na revisão, já corrigidos:** contagem de instâncias que somava ao arquivo de origem os componentes criados por ele e confundia os de biblioteca com o mesmo nome, abas da barra superior que mudavam de lugar, mensagens com "I/O error:", Enter duas vezes no cartão que cancelava o pedido, promessa de lembrar uma aprovação que não é lembrada, troca de projeto que deixava passar um pedido sobre o anterior, marca perdida ao exportar sobre um `theme.css` acima de 512 KiB, ordem dos arquivos de configuração do Vite, configuração alterada enquanto a prévia iniciava, prévia recusada que não podia ser confirmada de novo e conteúdo de `.ENV` visível em pedidos de permissão. Todos têm testes automatizados, com duas ressalvas: na troca de projeto e na conferência feita logo antes de iniciar a prévia, os testes cobrem as funções usadas, e não o comando inteiro. Nenhum foi conferido de novo na janela.
- **Ainda sem conferência na janela:** as montagens isoladas de **Analisar todos**, **Reiniciar**, cancelar durante a instalação e um agente real.
- **Tela em branco escura:** o Canvas começa com uma tela escura em todos os perfis, enquanto o app criado pode ser claro, como no Acme. Falta decidir se ela deve seguir a página do app. Mudar só o fundo não basta: os campos e cartões que o editor insere também têm cores escuras fixas, e a mesma tela é usada em novos arquivos e nos templates.
- **Componentes de bibliotecas na prévia:** os que existem só no perfil, como os do Material UI, continuam como **Prévia simulada** mesmo com a prévia real aberta, porque o inspetor só conhece os componentes do repositório. Mostrar os da biblioteca exige identificá-los em `node_modules`, o que fica para um desenho próprio.
- **Plataformas:** só o macOS foi exercitado. Windows, Linux, Node.js 22.12 e Yarn 4 não foram testados.
- **Tema nas montagens isoladas:** em um app com Material UI, a verificação de estilos monta os componentes sem o `ThemeProvider` de `src/main.tsx`, então eles aparecem com as cores padrão da biblioteca. Hoje a pessoa precisa criar um provider e escolhê-lo em **Contexto**, como explica o [guia](../../guia-de-uso.md#design-systems-code-connect-e-componentes). Falta decidir se o projeto criado já deve trazer esse provider escolhido.
- **Limites aceitos:** o que a aprovação e a verificação do ambiente não cobrem está em [Rodar projeto](../../code-e-agente.md#rodar-projeto). O que muda na exportação está em [Exportar tokens em CSS e Tailwind](../../guia-de-uso.md#exportar-tokens-em-css-e-tailwind). O que a aprovação da prévia não cobre está em [Componentes React no Code Connect](../../guia-de-uso.md#componentes-react-no-code-connect).
