# src-tauri/src/acp — Cliente ACP, Turnos, Segurança de Arquivos e Skills

Domínio de integração com agentes externos via Agent Client Protocol (ACP v1 sobre stdio), isolamento de sistema de arquivos do repositório e verificações aprendidas localmente.

## Mapa do módulo

- [mod.rs](mod.rs) — declarações do módulo e constantes compartilhadas (`BRIDGE_TOKEN_ENV`, `DESIGN_PREFIX`).
- [protocol.rs](protocol.rs) — tipos JSON-RPC 2.0 do ACP v1 (`AgentProvider`, `AcpHarnessConfig`, `PermissionMode`) e eventos enviados ao frontend.
- [providers.rs](providers.rs) — registro declarativo de provedores (**Devin CLI**, **Claude Code**, **Codex** e **Personalizado**), detecção local, resolução híbrida (binário local ou fallback `npx` com versão pinada), mapeamento de modos por área e dicas neutras de login.
- [config_store.rs](config_store.rs) — persistência atômica e privada (`0600` no Unix) em `dev.figmify.app/acp-config-v1.json` (sem `env` nem `Bypass`) e aprovações `npx` por hash SHA-256 em `dev.figmify.app/acp-adapter-trust-v1.json`.
- [client.rs](client.rs) — cliente assíncrono (`devin acp`, `claude-agent-acp`, `codex-acp`, executável personalizado ou `--acp-mock-agent`), handshake `authenticate` (`api-key` no Codex), `_meta` específico por provedor, verificação de falhas `mcp__*__startup`, troca inline de opções (`set_config_option`), streaming, permissões (`command` string ou array/`cmd`) e callbacks `fs/*`.
- [files.rs](files.rs) — guardião de caminhos relativos ao repositório (`scoped_entry`, `write_scoped_file`, `write_scoped_bytes`), bloqueando também `.claude`, `.codex` e `.mcp.json` (a única exceção é `skill_entry`, para skills do catálogo do Figmify), usado por exportações e leitor de arquivos.
- [turn.rs](turn.rs) — preparação de prompts com alvo explícito do Figma, resumo de continuação de histórico, validação e salvamento de prévias em `.figmify/preview-<id>.png`.
- [chat_history.rs](chat_history.rs) — histórico persistido localmente em `dev.figmify.app/chats-v1/<repo-hash>/<mode>/`, estritamente separado entre `design` (Canvas & IR) e `code` (Code), sem gravar blobs base64 de capturas.
- [details.rs](details.rs) — projeção somente leitura dos metadados da sessão (`description` de comandos, tipo `select`/`boolean` em opções) para a interface.
- [inventory.rs](inventory.rs) — descoberta local unificada e somente leitura para Devin CLI (`skills/mcp list --json`), Claude Code (`.claude/skills`, `.agents/skills`, `.mcp.json`, `~/.claude.json`, `.claude/settings(.local).json`) e Codex (`.agents/skills`, `.codex/skills`, `.codex/config.toml` e `$CODEX_HOME`).
- [skills.rs](skills.rs) — catálogo controlado de verificações locais aprendidas por repositório/DS (`dev.figmify.app/skills-v1`).
- [mock_agent.rs](mock_agent.rs), [mock_design.rs](mock_design.rs), [mock_preview.rs](mock_preview.rs) — simulador offline e determinístico.
- [tests.rs](tests.rs) — testes stdio de ponta a ponta com binário de teste isolado.
- [diagnostics.rs](diagnostics.rs) — diagnóstico do provedor e teste da ponte MCP com dados de exemplo.

## Invariantes críticos

- **Sessões Canvas e Code isoladas:** `Mode::Design` e `Mode::Code` têm clientes, históricos e permissões independentes, com no máximo um turno por vez (`ManagedAppState::turn`). Em `Mode::Design`, `fs.writeTextFile` é `false` e callbacks de escrita são bloqueados; Claude Code recebe `disallowedTools` (`Bash`, `Edit`, `Write`, `NotebookEdit`) + `default`, e Codex opera em `read-only` (`INITIAL_AGENT_MODE=read-only`). O `taskKind` `tokens_suggest` é a análise somente leitura de Tokens nessa sessão: não abre `canvas_write` nem exige MCP ao vivo. `tokens_configure` é recusado nela.
- **Segurança de arquivos (`files.rs`):** todo caminho relativo vindo do agente ou da interface deve passar por `files.rs`, que bloqueia travessia (`..`), caminhos absolutos, links simbólicos escapando do repositório e segmentos protegidos (`.git`, `.ssh`, `.devin`, `.claude`, `.codex`, `.vscode`, `.mcp.json`), em qualquer grafia que o APFS ou o HFS+ trate como o mesmo nome (`.ßh` abre `.ssh`; compare com `is_protected`, nunca só com minúsculas ASCII), e grava de forma atômica via `crate::fs_atomic`.
- **Persistência sem segredos (`config_store.rs`):** `acp-config-v1.json` nunca grava `env` (chaves de API/tokens), `approveNpxFallback` nem `Bypass` (sempre rebaixado para `Manual`); `acp-adapter-trust-v1.json` guarda apenas hash SHA-256 e data da aprovação `npx`.
- **Zero vazamento de dados sensíveis (`details.rs`, `inventory.rs`):** nunca encaminhe `_meta` arbitrário, argumentos de inicialização, URLs/definições de servidores MCP, variáveis de ambiente ou credenciais para a interface ou logs.
- **MCPs do Design System (`providers::design_servers`):** só os do perfil ativo, do catálogo de `design_systems/toolkit.rs`, apenas em Code local, com autorização para a versão exata a cada sessão. Não persistir a autorização nem criar arquivos de configuração do provedor.
- **Turnos e prévias (`turn.rs`):** cada turno carrega um destino explícito do Figma e um caminho exclusivo de prévia gerado pelo backend; nunca resolva nomes de arquivo citados no texto da resposta do modelo ou em turnos anteriores.
- **Integridade do catálogo (`skills.rs`):** persista apenas contadores, preferências e timestamps; todas as instruções vêm exclusivamente do catálogo controlado em código, nunca de saída de modelo, arquivo `.fig` ou repositório do usuário. O simulador nunca alimenta aprendizado.
- **Modos de permissão e opções:** `Manual` (padrão), `Edit`, `Smart` e `Bypass` aplicam-se a Devin local (fora de `--cloud`/`--sandbox`), Claude Code e Codex. Em `Manual`, o app intercepta `fs/write_text_file` antes de gravar. `acp_set_config_option` recusa alterar `mode`, e só persiste `model` fora do simulador e do Devin `--cloud`.
- **Raciocínio e turno vazio (`client.rs`):** o cliente avisa que o agente está pensando, sem encaminhar o texto do raciocínio. Um turno encerrado sem resposta vira `stopReason: "empty_response"`, reconhecido pela mensagem do provedor, e não um erro de protocolo.

## Validação e skill

Use a skill [`mcp-server-and-acp-change`](../../../.agents/skills/mcp-server-and-acp-change/SKILL.md) ao alterar provedores, permissões, prompts ou integração MCP.

```bash
pnpm test:rust
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored
```
