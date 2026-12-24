# src-tauri/src/dev_server — Detecção e Ciclo de Vida do Servidor Local

Detecta servidores de desenvolvimento Node/JS no repositório selecionado (Vite, Next.js, Astro, React Router, Remix, Nuxt, SvelteKit, Angular, CRA, Rsbuild, Parcel, Webpack e scripts `dev`/`start`/`serve` genéricos, inclusive workspaces) e gerencia início, parada, reinício e saída sanitizada na aba **Code**.

## Mapa do módulo

- [mod.rs](mod.rs) — `DevServerManager`, ciclo de vida assíncrono, eventos `dev-server:updated`, diagnóstico de falhas e comandos Tauri (`dev_server_state`, `start_dev_server`, `stop_dev_server`, `restart_dev_server`, `resolve_dev_server_conflict`, `clear_dev_server_logs`).
- [detect.rs](detect.rs) — análise puramente estática de `package.json`, lockfiles, workspaces e `vite.config.*` via `scoped_entry` (sem executar código do repositório).
- [dependencies.rs](dependencies.rs) — verificação puramente estática das dependências instaladas (`Ready`, `Missing`, `Outdated`, `Unknown`).
- [runner.rs](runner.rs) — resolução segura de `pnpm`/`npm`/`yarn`/`bun` fora do repositório, execução direta sem shell, normalização de URLs locais, redação de segredos em logs e encerramento por grupo de processos.
- [conflict.rs](conflict.rs) — diagnóstico de porta ocupada, validação do Vite local e identificação do processo Node.js para conexão ou encerramento confirmado.
- [trust.rs](trust.rs) — registro local de aprovação por projeto/script em `dev.figmify.app/dev-server-trust-v1.json` usando apenas hashes SHA-256 e timestamps.
- [tests.rs](tests.rs) — testes unitários de detecção, confiança, redação, extração de URLs e encerramento de processo real.

## Invariantes críticos

- **Análise puramente estática (`detect.rs`):** leia arquivos do repositório somente via `crate::acp::files::scoped_entry` (rejeita links simbólicos e travessia); nunca execute código ou comandos durante a detecção. A única exceção é a leitura de `node_modules` em `dependencies.rs`, que segue links (pnpm, workspaces) desde que o destino canônico fique dentro do repositório.
- **Execução sem shell e sem comando livre da UI (`mod.rs`, `runner.rs`):** para iniciar, a interface envia apenas `targetId` + `revision` + `trust`. O backend revalida o plano no disco, exige aprovação quando o fingerprint do script muda e executa o binário do gerenciador diretamente (nunca dentro do repositório alvo e nunca via `sh`/`bash`/`cmd`).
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
