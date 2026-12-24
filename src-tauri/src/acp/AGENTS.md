# src-tauri/src/acp — Cliente ACP, Turnos, Segurança de Arquivos e Skills

Domínio de integração com agentes externos via Agent Client Protocol (ACP v1 sobre stdio), isolamento de sistema de arquivos do repositório e verificações aprendidas localmente.

## Mapa do módulo

- [protocol.rs](protocol.rs) — tipos JSON-RPC 2.0 do ACP v1 e eventos enviados ao frontend.
- [client.rs](client.rs) — cliente assíncrono (`devin acp`, outro binário compatível ou `--acp-mock-agent`), streaming, permissões e callbacks `fs/*`.
- [files.rs](files.rs) — guardião de caminhos relativos ao repositório (`scoped_entry`, `write_scoped_file`, `write_scoped_bytes`), usado também por exportações e leitor de arquivos.
- [turn.rs](turn.rs) — preparação de prompts com alvo explícito do Figma, resumo de continuação de histórico, validação e salvamento de prévias em `.figmify/preview-<id>.png`.
- [chat_history.rs](chat_history.rs) — histórico persistido localmente em `dev.figmify.app/chats-v1/<repo-hash>/<mode>/`, estritamente separado entre `design` (Canvas & IR) e `code` (Code), sem gravar blobs base64 de capturas.
- [details.rs](details.rs) — projeção somente leitura dos metadados da sessão para a interface.
- [inventory.rs](inventory.rs) — descoberta local do Devin CLI (`devin skills list --json`, `devin mcp list --json`).
- [skills.rs](skills.rs) — catálogo controlado de verificações locais aprendidas por repositório/DS (`dev.figmify.app/skills-v1`).
- [mock_agent.rs](mock_agent.rs), [mock_design.rs](mock_design.rs), [mock_preview.rs](mock_preview.rs) — simulador offline e determinístico.
- [tests.rs](tests.rs) — testes stdio de ponta a ponta com binário de teste isolado.

## Invariantes críticos

- **Sessões Canvas e Code isoladas:** `Mode::Design` e `Mode::Code` têm clientes, históricos e permissões independentes, com no máximo um turno por vez (`ManagedAppState::turn`). Callbacks ACP de escrita em disco são bloqueados em modo Design.
- **Segurança de arquivos (`files.rs`):** todo caminho relativo vindo do agente ou da interface deve passar por `files.rs`, que bloqueia travessia (`..`), caminhos absolutos e links simbólicos escapando do repositório, e grava de forma atômica via `crate::fs_atomic`.
- **Zero vazamento de dados sensíveis (`details.rs`, `inventory.rs`):** nunca encaminhe `_meta` arbitrário, argumentos de inicialização, URLs/definições de servidores MCP, variáveis de ambiente ou credenciais para a interface ou logs.
- **Turnos e prévias (`turn.rs`):** cada turno carrega um destino explícito do Figma e um caminho exclusivo de prévia gerado pelo backend; nunca resolva nomes de arquivo citados no texto da resposta do modelo ou em turnos anteriores.
- **Integridade do catálogo (`skills.rs`):** persista apenas contadores, preferências e timestamps; todas as instruções vêm exclusivamente do catálogo controlado em código, nunca de saída de modelo, arquivo `.fig` ou repositório do usuário. O simulador nunca alimenta aprendizado.
- **Modos de permissão:** `Manual` (padrão), `Edit`, `Smart` e `Bypass` aplicam-se apenas ao Devin local via ACP; em `Manual`, o app intercepta `fs/write_text_file` antes de gravar.

## Validação

```bash
pnpm test:rust
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored
```
