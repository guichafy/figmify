# src-tauri/src/dev_server — Detecção e Ciclo de Vida do Servidor Local

Detecta servidores de desenvolvimento Node/JS no repositório selecionado (Vite, Next.js, Astro, React Router, Remix, Nuxt, SvelteKit, Angular, CRA, Rsbuild, Parcel, Webpack e scripts `dev`/`start`/`serve` genéricos, inclusive workspaces) e gerencia início, parada, reinício e saída sanitizada na aba **Code**.

## Mapa do módulo

- [mod.rs](mod.rs) — `DevServerManager`, ciclo de vida assíncrono, eventos `dev-server:updated`, diagnóstico de falhas e comandos Tauri (`dev_server_state`, `start_dev_server`, `stop_dev_server`, `restart_dev_server`, `resolve_dev_server_conflict`, `clear_dev_server_logs`, `project_environment`, `run_project`, `install_dependencies`).
- [run.rs](run.rs) — instala as dependências e depois inicia o servidor, como uma sequência única que pode ser cancelada (`DevServerStatus::Installing`).
- [detect.rs](detect.rs) — análise puramente estática de `package.json`, lockfiles, workspaces e `vite.config.*` via `scoped_entry` (sem executar código do repositório).
- [dependencies.rs](dependencies.rs) — verificação puramente estática das dependências instaladas (`Ready`, `Missing`, `Outdated`, `Unknown`).
- [revision.rs](revision.rs) — hash de tudo o que decide o que uma instalação baixa e executa: manifestos da raiz e dos workspaces, configuração dos gerenciadores e arquivos de travamento.
- [install.rs](install.rs) — plano de instalação (`InstallPlan`), argumentos fixos por gerenciador e registro próprio de aprovação em `dev.figmify.app/install-trust-v1.json`.
- [environment.rs](environment.rs) — verificação de Node.js, gerenciador e Google Chrome antes de instalar ou rodar (`EnvironmentReport`).
- [runner.rs](runner.rs) — resolução segura de `pnpm`/`npm`/`yarn`/`bun` fora do repositório, execução direta sem shell, `PATH` sem pastas do repositório, normalização de URLs locais, redação de segredos em logs e encerramento por grupo de processos.
- [conflict.rs](conflict.rs) — diagnóstico de porta ocupada, validação do Vite local e identificação do processo Node.js para conexão ou encerramento confirmado.
- [trust.rs](trust.rs) — registro local de aprovação por projeto/script em `dev.figmify.app/dev-server-trust-v1.json` usando apenas hashes SHA-256 e timestamps. Todo registro de aprovação, inclusive o da prévia de **Componentes**, é alterado sob `lock_ledgers` e gravado por `write_ledger`.
- [tests.rs](tests.rs) — testes unitários de detecção, confiança, redação, extração de URLs e encerramento de processo real.
- [run_tests.rs](run_tests.rs) — testes da sequência de instalação com processos reais e um `npm` falso. A ordem dos eventos vem de arquivos e travas, nunca de esperas por tempo.

## Invariantes críticos

- **Análise puramente estática (`detect.rs`):** leia arquivos do repositório somente via `crate::acp::files::scoped_entry` (rejeita links simbólicos e travessia); nunca execute código ou comandos durante a detecção. A única exceção é a leitura de `node_modules` em `dependencies.rs`, que segue links (pnpm, workspaces) desde que o destino canônico fique dentro do repositório.
- **Execução sem shell e sem comando livre da UI (`mod.rs`, `runner.rs`):** para iniciar, a interface envia apenas `targetId` + `revision` + `trust`. O backend revalida o plano no disco, exige aprovação quando o fingerprint do script, ou dos scripts `pre` e `post` que rodam com ele, muda e executa o binário do gerenciador diretamente (nunca dentro do repositório alvo e nunca via `sh`/`bash`/`cmd`).
- **Aprovação da instalação (`install.rs`, `revision.rs`):** é separada da aprovação do script e vale só para a revisão exata. O que não puder ser lido ou acompanhado (link simbólico, dependência local como `file:`, padrão de workspace desconhecido, pasta dentro de outro workspace) deixa a revisão incompleta, que nunca é confiável. Um registro corrompido não aprova nada, `begin`/`finish` nunca criam aprovação, e `begin` exige plano confiável ou confirmação feita agora. Procure arquivos conhecidos pelo caminho, nunca comparando nomes listados: o APFS abre `package.json` também por nomes com letras Unicode equivalentes. Limites aceitos: a revisão não acompanha arquivos que os manifestos apenas indicam (código de `postinstall`, `yarn-path`), um `.yarnrc` acima do repositório, `mise.<env>.toml` nem `.nvmrc`, e a aprovação do script não cobre `.npmrc` e `.yarnrc`.
- **Sequência de instalação (`run.rs`):** a instalação ocupa `InnerState::process`, então parar, trocar de projeto e sair do app a encerram como fazem com o servidor. O comando responde logo após iniciar o processo, e `op_lock` fica livre durante a instalação.
  - A tarefa que espera o processo apenas o recolhe. Quem continua é outra tarefa, que não fica em `RunningProcess` (`stop_locked` espera as tarefas dali com `op_lock` na mão). Ela pega `op_lock`, desiste se `run_seq` mudou ou se há uma parada na fila e só o solta depois que o servidor iniciou. `supervise` encerra com erro e libera `node_modules` se ela falhar com um pânico.
  - Todo comando que inicia algo começa por `DevServerManager::enter`, que lê `stop_requests` antes de esperar por `op_lock`. Passe esse valor adiante e chame `refuse_if_stopped` logo antes de `begin`, de `conflict::release` e de cada processo: uma parada pedida durante a preparação não pode executar nada.
  - Leia o plano de novo logo antes de `begin` e do processo, e recuse se a revisão não for a que a pessoa viu. `approve` registra só as revisões exatas recebidas. `finish` só roda depois de uma instalação que terminou bem, e `undo_begin` só quando o processo nem chegou a iniciar.
  - O servidor só inicia se o script ainda for o aprovado, mesmo que a instalação tenha alterado o `package.json`.
  - `install_finished` só é verdadeiro no `Stopped` de uma instalação sem início que terminou bem. Quem acompanha a instalação depende dele: npm, pnpm e Yarn 1 gravam o marcador antes dos scripts do projeto, então o plano de uma instalação cancelada também pode aparecer como `Ready`.
- **Troca de projeto:** `stop_for_repo_change` devolve a trava `op_lock`. Quem troca o workspace a mantém até terminar, e todo comando lê o projeto aberto depois de obtê-la. Sem isso, um `refresh` no meio da troca traria de volta a pasta anterior.
- **`node_modules` tem um só escritor:** `ManagedAppState::node_modules` fica com a instalação, com a configuração do Fast Refresh ou com o pedido ao agente em Code. Use sempre `try_lock`, nunca espere. Iniciar um projeto pronto e conversar no Canvas não usam essa trava.
- **Projeto criado pelo Figmify:** `trust_created_project` só pode ser chamada por `start_project`, logo após a criação. A marca vale para a pasta canônica neste computador, e cópias ou pastas movidas não a herdam. Limite aceito: as aprovações e a marca seguem o caminho da pasta, então outro repositório colocado no caminho de um projeto excluído, com o mesmo script `dev` e com `node_modules` presente, roda sem pergunta. `created_project_lacks` usa a mesma marca para avisar sobre componentes que faltam ao trocar o Design System. Se o registro não puder ser lido, ela devolve erro, e não uma lista vazia. A prévia de **Componentes** só é renovada enquanto `vite.config.ts` e `dev-mocks.ts` forem os originais.
- **Programas do repositório nunca são escolhidos (`runner.rs`):** antes de procurar um binário, saem da lista as pastas relativas, vazias ou que passam pelo repositório (mesmo por link), e as pastas cujo `node` aponta para dentro dele. Essa mesma lista é o `PATH` do processo filho.
- **Todo processo de gerenciador começa em `runner::manager_command`:** ele impede o Corepack de ler `.corepack.env` do projeto, que poderia trocar o gerenciador por um programa do repositório.
- **Verificação do ambiente (`environment.rs`):** roda antes de qualquer confirmação, então nunca executa código do repositório. `--version` parte da pasta temporária, com `PATH` sem pastas do repositório, `COREPACK_ENABLE_NETWORK=0` e limite de 5 segundos. O Chrome não é aberto. Só o Node.js antigo em projeto criado pelo Figmify bloqueia; versão desconhecida não bloqueia.
- **Porta ocupada:** a escolha envia somente o identificador descartável do conflito e a ação tipada (`connect` ou `restart`). Nunca aceite PID ou porta da interface nem confie apenas nos logs. Confira o processo e o projeto novamente antes de enviar SIGTERM individual.
- **Vite externo:** para o script aprovado, descubra as portas pelos processos Node.js do usuário na pasta exata do script. Não faça varredura de portas. Confirme a identidade do processo e a resposta do Vite em loopback. A conexão externa nunca recebe um `RunningProcess`. Desconectar, trocar de repositório ou fechar o app deve preservar o processo externo.
- **Sem processos órfãos (`runner.rs`):** no Unix o servidor inicia em grupo próprio (`process_group(0)`) e é encerrado por sinal no grupo (`SIGTERM` → `SIGKILL`); o mesmo ocorre ao trocar de projeto/repositório ou sair do app (`RunEvent::Exit`).
- **Independência de Design System e ACP:** trocar Design System ou configurações do agente não derruba o servidor local; apenas trocar de projeto, trocar de repositório ou fechar o app encerra o processo.
- **Privacidade nos logs e no disco (`runner.rs`, `trust.rs`):** remova ANSI, redija segredos/credenciais antes de enviar linhas à interface e nunca persista caminhos de projeto ou scripts em texto puro no arquivo de confiança.

## Validação

```bash
pnpm test:rust
pnpm check:harness
```
