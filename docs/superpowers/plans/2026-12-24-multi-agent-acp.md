# ACP Multi-Agente (Devin CLI, Claude Code e Codex) — Plano de Implementação

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Evoluir o harness ACP do Figmify para suportar **Devin CLI**, **Claude Code** (`claude-agent-acp`) e **Codex** (`codex-acp`) com máximo reuso arquitetural e paridade completa de MCPs, skills, inventário local, permissões, isolamento de Design e interface neutra.

**Architecture:** Um único cliente ACP v1 (`AcpClientManager`), um único servidor MCP embutido (`mcp_server`) e uma única UI passam a ser guiados por um registro declarativo de provedores (`src-tauri/src/acp/providers.rs` + espelho puro `src/agent/providers.ts`). Especificidades de detecção, lançamento híbrido (adaptador local → fallback `npx` pinado com confiança SHA-256), autenticação `api-key`, isolamento do modo Design (`disallowedTools` / `read-only` / `fs.writeTextFile=false`), inventário local e rótulos ficam encapsuladas por provedor, enquanto `session/set_config_option` habilita negociação de modelo/modo e troca inline no `SessionPanel` com persistência segura em `dev.figmify.app/acp-config-v1.json`.

**Tech Stack:** Rust (Tauri v2, Tokio, `serde_json`, `sha2`, `tempfile`, `dirs`), ACP v1 (JSON-RPC 2.0 sobre stdio), MCP `2025-11-25`, React 19, TypeScript 5.8, Tailwind CSS v4, Node test runner (`--experimental-strip-types`), Playwright.

**Spec:** [2026-12-24-multi-agent-acp-design.md](../specs/2026-12-24-multi-agent-acp-design.md)

## Global Constraints

- **Worktree:** trabalhar exclusivamente em `.worktrees/multi-agent-acp` (branch `feat/multi-agent-acp`); nunca fazer `git commit` ou `git push` sem pedido explícito do usuário (`AGENTS.md`).
- **Versões pinadas dos adaptadores (`npx` fallback):** `@agentclientprotocol/claude-agent-acp@0.119.2` e `@agentclientprotocol/codex-acp@2.16.1`.
- **Sem novas crates no `Cargo.lock`:** manter `cargo test --manifest-path src-tauri/Cargo.toml --locked` funcionando offline (usar parser TOML mínimo dedicado para `[mcp_servers.*]` do Codex).
- **Segurança e privacidade:** nunca persistir `env` (chaves de API) nem `permissionMode: "bypass"` em disco; nunca encaminhar `_meta` arbitrário, argumentos, URLs, headers, caminhos absolutos ou tokens para UI, logs ou testes; todo acesso a arquivo no repositório passa por `src-tauri/src/acp/files.rs`; arquivos locais gravados atomicamente com `tempfile` + `persist` (`0600` no Unix para `acp-config-v1.json`).
- **Isolamento Canvas vs Code:** sessões, históricos, pontes MCP e permissões continuam separados; `Mode::Design` nunca grava arquivos no repositório (`fs.writeTextFile: false`, recusa de `fs/write_text_file`, `disallowedTools` no Claude Code e `read-only` no Codex).
- **Idioma e estilo:** textos da interface e documentação em português do Brasil com acentuação correta; identificadores, comentários de código e nomes de testes em inglês; não rodar `cargo fmt` no projeto inteiro.
- **Compatibilidade Node strip-types:** `src/agent/providers.ts` e `src/agent/session.ts` devem permanecer puros (sem JSX, sem `enum`, usando `import type` e extensão `.ts` nos imports relativos).
- **Fronteira IPC e Semgrep:** `invoke`/`listen` apenas em `src/lib/tauri.ts`; comandos Tauri com I/O são `async` com `spawn_blocking`; paridade estrita entre `src-tauri/src/lib.rs`, `src/lib/tauri.ts` e `tests/studio/tauri.mjs` validada por `pnpm check:harness`.
- **Identificadores imutáveis:** preservar `dev.figmify.app`, `.figmify/`, `figmify.connect.json`, chaves `figmify.*` e metadados `figmify` no `.fig`.

## Review Focus

1. **Arquivo `acp-config-v1.json` corrompido ou adulterado manualmente com `"bypass"` ou `"env"`:** no arranque, JSON inválido faz fallback seguro para detecção automática sem pânico; `"bypass"` é sempre rebaixado para `"manual"` e `"env"` nunca é carregado do disco. *(Coberto na Task 1.)*
2. **Sobrescrever `Executável ACP` com binário desconhecido (ex.: `outro-agente`) enquanto um preset com `Bypass` ou `npx` estava ativo:** alterna `provider` para `Custom`, remove `permissionMode`, nunca envia `_meta` proprietário (`claudeCode`/`mcpStartupAwaitTimeoutMs`), nunca aciona `npx` nem inventário de outro provedor. *(Coberto nas Tasks 1, 3 e 8.)*
3. **Adaptador enviando edição em um único `tool_call` já concluído com `locations` (sem `tool_call_update`) ou falhando `mcp__figmify__startup` no `session/new`:** `Turn::record` contabiliza `changedFiles: true` e `completedTools >= 1` (mantendo prévia automática e `skills.rs`), enquanto falha `mcp__figmify__startup` aborta `acp_connect` em Design e rebaixa `mcpLive`/`mcpAttached` com aviso em Code. *(Coberto na Task 3.)*
4. **Symlink escapando do repositório, arquivo >1 MiB ou segredos em `.claude/` / `.codex/` / `.mcp.json` / `SKILL.md` durante inventário local:** entradas perigosas ou malformadas são ignoradas sem quebrar o restante do inventário e zero segredos/caminhos/URLs/args aparecem na saída. *(Coberto na Task 4.)*
5. **Chamar `acp_set_config_option` com `configId: "mode"`, durante turno ativo, ou em simulador/`Devin --cloud`:** alteração de `mode` é recusada; chamada concorrente com turno falha via `reserve_turn()`; troca de modelo em simulador ou `Devin --cloud` nunca sobrescreve `acp-config-v1.json`. *(Coberto nas Tasks 3 e 5.)*

---

## File Structure

| Arquivo | Ação | Responsabilidade |
| --- | --- | --- |
| `src-tauri/src/acp/providers.rs` | Criar | `AgentProvider`, `DetectedAgent`, `ResolvedLaunch`, detecção de adaptadores/CLIs/`npx`, resolução de comando/env, mapeamento de `PermissionMode` por `(AgentProvider, Mode)` e rótulos/auth. |
| `src-tauri/src/acp/config_store.rs` | Criar | Persistência atômica `dev.figmify.app/acp-config-v1.json` (sem `env` nem `Bypass`) e registro de confiança SHA-256 `dev.figmify.app/acp-adapter-trust-v1.json` para fallback `npx`. |
| `src-tauri/src/acp/protocol.rs` | Modificar | `AgentProvider` em `AcpHarnessConfig`, campo transitório `approve_npx_fallback`, inferência retroativa de provedor e re-exportação de tipos. |
| `src-tauri/src/acp/files.rs` | Modificar | Bloquear `.claude` e `.codex` em `scoped_entry`. |
| `src-tauri/src/acp/details.rs` | Modificar | `Setting.option_type` (`"select"`/`"boolean"`), `Command.description`, helpers de lookup de opção (`model`/`mode`/`by_id`) e atualização por retorno de `session/set_config_option`. |
| `src-tauri/src/acp/client.rs` | Modificar | `area: Mode` explícito, `fs.writeTextFile` condicional, handshake `authenticate` (`api-key` no Codex), `_meta` por provedor no `session/new`, `early_updates` para `mcp__*__startup`, negociação de modo/modelo via `set_config_option`/`set_mode`/`set_model`, `set_config_option` público, normalização de `PermissionInput` e `Turn::record`. |
| `src-tauri/src/acp/inventory.rs` | Modificar | Inventário seguro para Devin CLI, Claude Code (`.claude/skills`, `.agents/skills`, `.mcp.json`, `~/.claude.json`, `.claude/settings*.json`) e Codex (`.agents/skills`, `.codex/skills`, `.codex/config.toml`) com parser TOML mínimo sem novas crates. |
| `src-tauri/src/acp/tests.rs` | Modificar | Fixtures `stdio` ponta a ponta para Devin, Claude Code e Codex. |
| `src-tauri/src/mcp_server/mod.rs` & `compose.rs` & `tests.rs` | Modificar | Negociação `protocolVersion` (`2025-11-25`..`2024-11-05`) + `instructions`, remoção de `oneOf` em `compose_frame`, `additionalProperties` em `variantProps`, labels neutros `"Agente: ..."`. |
| `src-tauri/src/workspace/mod.rs` & `template_studio.rs` | Modificar | `detected_agents` em `WorkspaceSnapshot` (removendo `devin_detected`/`devin_path`), carga de `ConfigStore` no startup, `Mode::Design` no `template_studio`. |
| `src-tauri/src/browser/code_browser.rs` | Modificar | `can_share` restringindo `--cloud` ao provedor `Devin`. |
| `src-tauri/src/acp/mock_agent.rs` & `mock_preview.rs` | Modificar | Copy neutra e suporte a `session/set_config_option` no simulador local. |
| `src-tauri/src/lib.rs` & `prompt_tests.rs` | Modificar | `update_acp_config` async com `AdapterTrustStore` + `ConfigStore`, novo comando `acp_set_config_option`, passagem de `mode` ao cliente e atualização de `acp_inventory`. |
| `src/agent/providers.ts` | Criar | Espelho puro (Node strip-types) de provedores, presets, resolução de binário, auth hints e `canShareCodeBrowser`. |
| `src/types/index.ts` & `src/lib/tauri.ts` | Modificar | Contratos TypeScript e wrapper `acpSetConfigOption`. |
| `src/agent/session.ts` | Modificar | Permissões multi-provedor, descrições neutras, migração `--permission-mode` do Devin, `launchOptions` e `isSkillCommand`. |
| `src/shell/SettingsDialog.tsx` | Modificar | Seletor de provedor, status de detecção, confirmação única de `npx`, API key contextualizada, permissões multi-provedor e seção avançada. |
| `src/agent/SessionPanel.tsx`, `AgentPanel.tsx`, `useAgent.ts`, `CodeBrowser.tsx`, `App.tsx`, `TokensView.tsx`, `DesignSystemsDialog.tsx`, `FastRefresh.tsx`, `CanvasViewport.tsx` | Modificar | Troca inline de opções de sessão com sincronização de `acpConfig`, inventário dinâmico por provedor e copy neutra. |
| `tests/agent.test.mjs`, `tests/studio/tauri.mjs`, `tests/studio/navigation.spec.mjs`, `tests/studio/tokens.spec.mjs` | Modificar | Cobertura unitária e E2E dos três provedores, fallback `npx`, permissões, `Custom`, labels neutros em Tokens e troca inline de modelo. |
| `CLAUDE.md`, `docs/code-e-agente.md`, `docs/product-decisions.md`, `README.md`, `AGENTS.md` (raiz e módulos afetados) | Criar / Modificar | Ponte `@AGENTS.md` para Claude Code e documentação atualizada. |

---

## Tasks

### Task 1: Registro de provedores, detecção multi-CLI, persistência segura e proteção de `files.rs`

**Files:**
- Create: `src-tauri/src/acp/providers.rs`
- Create: `src-tauri/src/acp/config_store.rs`
- Modify: `src-tauri/src/acp/protocol.rs`
- Modify: `src-tauri/src/acp/files.rs:25-36`
- Modify: `src-tauri/src/acp/mod.rs`

**Interfaces:**
- Consumes: `crate::acp::turn::Mode`, `crate::error::{AppError, AppResult}`, `crate::fs_atomic::replace_file`.
- Produces:
  - `pub enum AgentProvider { Devin, ClaudeCode, Codex, Custom }` (em `protocol.rs`, `#[serde(rename_all = "snake_case")]`)
  - `AcpHarnessConfig`: adiciona `#[serde(default)] pub provider: Option<AgentProvider>` e `#[serde(default, skip_serializing)] pub approve_npx_fallback: bool`; método `pub fn effective_provider(&self) -> AgentProvider`.
  - `pub struct DetectedAgent { pub provider: AgentProvider, pub ready: bool, pub adapter_path: Option<String>, pub cli_path: Option<String>, pub uses_npx_fallback: bool, pub npx_package: Option<String>, pub npx_trusted: bool }`
  - `pub struct ResolvedLaunch { pub program: String, pub args: Vec<String>, pub extra_env: Vec<(String, String)>, pub is_mock: bool, pub uses_npx: bool, pub npx_package: Option<&'static str> }`
  - Em `providers.rs`:
    - `pub const CLAUDE_ACP_NPX_PACKAGE: &str = "@agentclientprotocol/claude-agent-acp@0.119.2";`
    - `pub const CODEX_ACP_NPX_PACKAGE: &str = "@agentclientprotocol/codex-acp@2.16.1";`
    - `pub fn infer_provider(binary: &str, args: &[String]) -> AgentProvider`
    - `pub fn detect_agents(trust: &AdapterTrustStore) -> Vec<DetectedAgent>`
    - `pub fn is_devin_cloud(config: &AcpHarnessConfig) -> bool`
    - `pub fn is_devin_sandbox(config: &AcpHarnessConfig) -> bool`
    - `pub fn target_acp_mode(config: &AcpHarnessConfig, area: Mode) -> AppResult<Option<&'static str>>`
    - `pub fn enforces_manual_write_guard(config: &AcpHarnessConfig, area: Mode) -> bool`
    - `pub fn resolve_launch(config: &AcpHarnessConfig, area: Mode, current_exe: &Path, trust: &AdapterTrustStore) -> AppResult<ResolvedLaunch>`
    - `pub fn auth_login_hint(provider: AgentProvider) -> &'static str`
    - `pub fn display_name(provider: AgentProvider) -> &'static str`
  - Em `config_store.rs`:
    - `pub struct AdapterTrustStore` (`default_store()`, `with_path(PathBuf)`, `is_trusted(&self, package: &str) -> bool`, `approve(&self, package: &str) -> AppResult<()>`)
    - `pub struct ConfigStore` (`default_store()`, `with_path(PathBuf)`, `load(&self) -> Option<AcpHarnessConfig>`, `save(&self, config: &AcpHarnessConfig) -> AppResult<()>`)

- [x] **Step 1: Escrever testes falhando em `files.rs`, `providers.rs` e `config_store.rs`**

Adicionar testes cobrindo:
1. `files.rs`: `write_scoped_file(dir, ".claude/settings.json", "{}")`, `read_scoped_file(dir, ".claude/hooks.json")`, `write_scoped_file(dir, ".codex/config.toml", "")` retornam `Err("Protected repository path")`.
2. `providers.rs`:
   - `infer_provider` reconhece `devin`+`acp` → `Devin`, `/opt/bin/claude-agent-acp` / `claude-code-acp` → `ClaudeCode`, `/usr/local/bin/codex-acp` → `Codex`, `outro-agente` → `Custom`.
   - `target_acp_mode` valida a matriz completa da spec:
     - `Devin` (Code & Design): `Manual`/`Edit` → `accept-edits`, `Smart` → `smart`, `Bypass` → `bypass`; `--cloud`/`--sandbox`/mock → `None`; `--permission-mode` em `args` → `Err`.
     - `ClaudeCode` Code: `Manual` → `default`, `Edit` → `acceptEdits`, `Smart` → `auto`, `Bypass` → `bypassPermissions`; Design (todos os modos inclusive `Bypass`) → `default`.
     - `Codex` Code: `Manual`/`Edit` → `workspace-write`, `Smart` → `agent`, `Bypass` → `agent-full-access`; Design (todos os modos inclusive `Bypass`) → `read-only`.
     - `Custom` → `None`.
   - `resolve_launch`:
     - `Devin` anexa `--model` e `--agent-type` ao `argv` (fora de `--cloud`).
     - `ClaudeCode` e `Codex` **nunca** anexam `--model` nem `--agent-type` ao `argv`; quando usando fallback `npx`, rejeita se `trust.is_trusted(pkg)` for `false` e retorna `npx -y <pkg>` quando aprovado; injeta `CLAUDE_CODE_EXECUTABLE`/`CODEX_PATH` apenas se CLI detectada e chave ausente em `config.env`; injeta `INITIAL_AGENT_MODE=read-only` para `Codex` em `Mode::Design`.
     - `Custom` preserva `binary`/`args` literalmente e nunca usa `npx`.
3. `config_store.rs` *(Review Focus #1)*:
   - `ConfigStore::save` omite `env` (ex.: `ANTHROPIC_API_KEY: "PRIVATE"`) e converte `Bypass` para `Manual`; arquivo no Unix tem modo `0600`.
   - `ConfigStore::load` sobre JSON corrompido retorna `None` sem pânico; sobre JSON adulterado contendo `"permissionMode": "bypass"` e `"env": {"CODEX_API_KEY": "LEAK"}` rebaixa `permission_mode` para `Manual` e retorna `env.is_empty()`.
   - `AdapterTrustStore::approve` persiste apenas hash SHA-256 + timestamp (nunca o texto do pacote ou caminhos); mudar versão do pacote (`@0.119.2` → `@0.120.0`) torna `is_trusted` `false`.

- [x] **Step 2: Rodar testes para confirmar falha**

Run: `cargo test --manifest-path .worktrees/multi-agent-acp/src-tauri/Cargo.toml --locked --lib acp::`
Expected: FAIL (módulos `providers`/`config_store` ausentes e `.claude`/`.codex` ainda não bloqueados).

- [x] **Step 3: Implementar `files.rs`, `protocol.rs`, `providers.rs`, `config_store.rs` e exportar em `acp/mod.rs`**

- Em `src-tauri/src/acp/files.rs`, incluir `".claude" | ".codex"` no `matches!` de `scoped_entry`.
- Em `src-tauri/src/acp/protocol.rs`, adicionar `AgentProvider`, campos `provider` e `approve_npx_fallback` em `AcpHarnessConfig`, e `effective_provider(&self)`.
- Em `src-tauri/src/acp/providers.rs`, implementar busca de executáveis (em `PATH` + `~/.local/bin`, `~/.devin/bin`, `~/.claude/local`, `~/.npm-global/bin`, `/opt/homebrew/bin`, `/usr/local/bin`, com sufixos `.exe`/`.cmd` no Windows), `detect_agents`, `resolve_launch` (com helper testável aceitando um `EnvProbe` / paths injetados nos testes), `target_acp_mode`, `enforces_manual_write_guard`, `auth_login_hint` e `display_name`.
- Em `src-tauri/src/acp/config_store.rs`, implementar `AdapterTrustStore` (`dev.figmify.app/acp-adapter-trust-v1.json`) e `ConfigStore` (`dev.figmify.app/acp-config-v1.json`) com gravação atômica (`NamedTempFile::new_in` + `persist`) e `Mutex` estático de escrita.

- [x] **Step 4: Rodar testes da Task 1 para confirmar aprovação**

Run: `cargo test --manifest-path .worktrees/multi-agent-acp/src-tauri/Cargo.toml --locked --lib acp::`
Expected: PASS para todos os testes de `files`, `providers`, `config_store` e existentes de `acp`.

---

### Task 2: Compatibilidade do servidor MCP embutido (negociação de versão e schemas sem `oneOf`)

**Files:**
- Modify: `src-tauri/src/mcp_server/mod.rs:285-305`, `830-865`, `1065-1410`
- Modify: `src-tauri/src/mcp_server/compose.rs:5-90`
- Modify: `src-tauri/src/mcp_server/tests.rs`

**Interfaces:**
- Consumes: existente em `mcp_server`.
- Produces:
  - `pub(crate) const SUPPORTED_MCP_PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];`
  - `pub(crate) fn negotiate_protocol_version(requested: Option<&str>) -> &'static str`
  - `initialize` em `run_mcp_server_stdio` responde com a versão negociada e `instructions` curtas/neutras conforme `read_only`.

- [x] **Step 1: Escrever testes falhando em `src-tauri/src/mcp_server/tests.rs`**

Adicionar testes verificando:
1. `negotiate_protocol_version` ecoa `"2025-11-25"`, `"2025-06-18"`, `"2025-03-26"`, `"2024-11-05"` e faz fallback para `"2025-11-25"` quando `None` ou versão desconhecida (`"2099-01-01"`).
2. Nenhum tool schema em `stdio_schemas(Access::Canvas, true)` ou `stdio_schemas(Access::ReadOnly, true)` ou `mcp_tool_schemas()` contém a chave `"oneOf"` em qualquer profundidade; `switch_instance_variant` define `"additionalProperties": {"type": "string"}` em `variantProps`; todos os `inputSchema` têm `"type": "object"` e `"properties"`.
3. `compose_frame` continua rejeitando elemento sem `nodeType` nem `componentName` (ou com ambos) via `Layer::parse`.
4. Rótulos de histórico gravados por `compose_frame`, `update_node`, `apply_auto_layout`, `bind_design_token`, `delete_nodes`, `create_component_set`, `switch_instance_variant`, `set_variable_mode` usam prefixo `"Agente:"` (sem `"Devin:"`).

- [x] **Step 2: Rodar testes para confirmar falha**

Run: `cargo test --manifest-path .worktrees/multi-agent-acp/src-tauri/Cargo.toml --locked --lib mcp_server::`
Expected: FAIL (`negotiate_protocol_version` ausente, `oneOf` presente em `compose_frame`, labels ainda contêm `"Devin:"`).

- [x] **Step 3: Implementar ajustes em `mcp_server/mod.rs` e `mcp_server/compose.rs`**

- Extrair `negotiate_protocol_version(params.get("protocolVersion").and_then(Value::as_str))` e usar no handler `"initialize"` junto com `instructions` curtas indicando escopo (`read_only` vs edição de Canvas).
- Remover `"oneOf"` de `compose::schema()` em `compose.rs`, esclarecendo na `description` de `elements.items` que exatamente um entre `nodeType` ou `componentName` deve ser informado.
- Definir `"variantProps": { "type": "object", "additionalProperties": { "type": "string" } }` em `switch_instance_variant`.
- Substituir labels `"Devin: ..."` por `"Agente: ..."` em `mcp_server/mod.rs` e `compose.rs`, e `"DevinScreen.fig"` por `"AgentScreen.fig"`.

- [x] **Step 4: Rodar testes da Task 2 para confirmar aprovação**

Run: `cargo test --manifest-path .worktrees/multi-agent-acp/src-tauri/Cargo.toml --locked --lib mcp_server::`
Expected: PASS.

---

### Task 3: Cliente ACP v1 unificado, `authenticate`, isolamento de Design, `set_config_option` e fixtures stdio dos 3 provedores

**Files:**
- Modify: `src-tauri/src/acp/details.rs`
- Modify: `src-tauri/src/acp/client.rs`
- Modify: `src-tauri/src/acp/tests.rs`

**Interfaces:**
- Consumes: `providers::{resolve_launch, target_acp_mode, enforces_manual_write_guard, auth_login_hint, display_name}`, `config_store::AdapterTrustStore`, `turn::Mode`.
- Produces:
  - Em `details.rs`:
    - `Setting` adiciona `#[serde(default = "default_option_type")] pub option_type: String` (`"select"` ou `"boolean"`).
    - `Command` adiciona `#[serde(default)] pub description: Option<String>`.
    - Métodos em `SessionDetails`: `pub(super) fn option(&self, id: &str) -> Option<&Setting>`, `pub(super) fn mode_option_id(&self) -> Option<&str>`, `pub(super) fn model_option_id(&self) -> Option<&str>`, `pub(super) fn is_mode_option(&self, id: &str) -> bool`, `pub(super) fn is_model_option(&self, id: &str) -> bool`, `pub(super) fn apply_options_response(&mut self, value: &Value) -> bool`.
  - Em `client.rs`:
    - `pub(crate) async fn connect_with_servers(&self, config: AcpHarnessConfig, area: Mode, cwd: PathBuf, servers: SessionServers, trust: &AdapterTrustStore, emitter: EventEmitter) -> AppResult<AcpSessionInfo>` (mantendo `connect(...)` de conveniência delegando com `Mode::Code` e `AdapterTrustStore::default_store()` ou `area` explícito).
    - `pub(crate) async fn send_prepared_prompt(&self, area: Mode, prompt_text: String, emitter: EventEmitter, cancel: &tokio::sync::watch::Receiver<()>) -> AppResult<Value>`
    - `pub async fn set_config_option(&self, config_id: &str, value: Value) -> AppResult<(AcpSessionInfo, bool)>` (o `bool` indica se a opção alterada é de modelo).

- [x] **Step 1: Escrever testes unitários e fixtures stdio falhando em `details.rs`, `client.rs` e `tests.rs`**

Adicionar testes cobrindo:
1. `details.rs`: parse de `available_commands_update` com `description` (sem `cognition.ai/category`), `Setting.option_type` (`"select"` vs `"boolean"`), `is_mode_option` / `is_model_option`, e `apply_options_response` (resetando `usage` quando o modelo muda).
2. `client.rs`:
   - `permission_input` aceita `command` como array (`["npm", "test", "--", "a b"]`) e `cmd` como string, redigindo segredos além do limite de preview e respeitando 256 KiB.
   - `evaluate_script` expõe `full_function` para `Calling evaluate_script from chrome-devtools` (Devin), `mcp__chrome-devtools__evaluate_script` (Claude Code), `chrome-devtools/evaluate_script` e `chrome_devtools__evaluate_script` (Codex).
   - `Turn::record` *(Review Focus #3)*: um único evento `tool_call` com `status: "completed"` e `locations: [{"path":"src/App.tsx"}]` (sem `kind` e sem `tool_call_update`) produz `completedTools == 1` e `changedFiles == true`; já `kind: "read"` com `locations` mantém `changedFiles == false`.
3. `tests.rs` — novas fixtures `FIGMIFY_TEST_STDIO` para:
   - **`claude-code` (Design e Code):** verifica `fs.writeTextFile == false` em Design + `_meta.claudeCode.options.disallowedTools` + `allowDangerouslySkipPermissions: false`, negociação de modo `default`/`acceptEdits` via `session/set_config_option` (untagged v1, sem `type: "id"`), negociação de modelo `claude-sonnet-4-6` via `session/set_config_option` (sem `--model` no argv!), `available_commands_update` com `description`, `set_config_option` inline recusando `mode` *(Review Focus #5)* e atualizando `model`/`effort`/`fast` (com `type: "boolean"` para `fast`).
   - **`codex` (Design, Code e `authenticate`):** verifica `authenticate` com `{"methodId":"api-key"}` quando `CODEX_API_KEY` está no `env` e `authMethods` anuncia `"api-key"` (com wire log contendo apenas `#N authenticate`, sem a chave!), `_meta.mcpStartupAwaitTimeoutMs == 5000`, `INITIAL_AGENT_MODE=read-only` em Design, `session/set_config_option` de modo (`read-only` / `workspace-write` / `agent` / `agent-full-access`) e modelo, e **falha `mcp__figmify__startup`** *(Review Focus #3)* abortando `acp_connect` em Design e rebaixando `mcpLive`/`mcpAttached` com evento `Error` em Code (e `mcp__chrome-devtools__startup` rebaixando `devtoolsAttached`).
   - **`custom-agent`** *(Review Focus #2)*: verifica que `Custom` não envia `_meta.claudeCode` nem `_meta.mcpStartupAwaitTimeoutMs` nem chama `session/set_mode`.

- [x] **Step 2: Rodar testes para confirmar falha**

Run: `cargo test --manifest-path .worktrees/multi-agent-acp/src-tauri/Cargo.toml --locked --lib acp::`
Expected: FAIL.

- [x] **Step 3: Implementar evoluções em `details.rs` e `client.rs`**

- Em `details.rs`: adicionar `option_type` e `description`, preservar `cognition.ai/*` com segurança e adicionar os helpers de opção.
- Em `client.rs`:
  - Trocar `local_permission_mode` por `providers::target_acp_mode` + `providers::enforces_manual_write_guard`, guardando `provider`, `area`, `target_mode` e `manual_write_guard` na struct `Connection`.
  - Trocar `design_only` inferido de `DESIGN_PREFIX` para usar explicitamente `self.area == Mode::Design` (mantendo defesa em profundidade se `DESIGN_PREFIX` aparecer).
  - No `Connection::initialize`:
    1. Enviar `clientCapabilities.fs.writeTextFile: self.area == Mode::Code`.
    2. Inspecionar `init_res["authMethods"]`; se `provider == Codex`, `config.env` tiver `CODEX_API_KEY` ou `OPENAI_API_KEY` não vazio e `authMethods` listar `"api-key"`, chamar `self.rpc("authenticate", json!({"methodId": "api-key"}))`.
    3. Montar `params` de `session/new` com `_meta` específico por provedor (`ClaudeCode` / `Codex`, nada para `Devin` / `Custom`).
    4. Capturar `mcp__figmify__startup` e `mcp__chrome-devtools__startup` com `status == "failed"` em `State::early_mcp_failures` enquanto `!state.info.connected`; ao concluir `session/new`, aplicar regras de falha (erro em Design se `figmify` falhou; rebaixar flags + `AcpUiEvent::Error` em Code).
    5. Negociar `target_mode` via `session/set_config_option` (se opção `mode` veio em `configOptions`, formato v1 untagged) ou fallback `session/set_mode` (`modeId`), atualizando `details`.
    6. Para provedores que não passam `--model` na linha de comando (`!Devin`), negociar `config.model` via `session/set_config_option` (opção `model`, formato v1 untagged) ou fallback `session/set_model` (`modelId`).
  - Implementar `AcpClientManager::set_config_option(config_id, value)`: recusar se `!connected`, se `details.is_mode_option(config_id)` ou se opção desconhecida; enviar `type: "boolean"` quando `option_type == "boolean"`, senão untagged v1 `{ sessionId, configId, value }`; atualizar `state.info.details` e emitir `AcpUiEvent::SessionChanged`.
  - Atualizar `permission_input`, detecção de `evaluate_script`, `Turn::record` e mensagem de erro `-32000` com `providers::auth_login_hint(self.provider)`.

- [x] **Step 4: Rodar testes da Task 3 para confirmar aprovação**

Run: `cargo test --manifest-path .worktrees/multi-agent-acp/src-tauri/Cargo.toml --locked --lib acp::`
Expected: PASS.

---

### Task 4: Inventário local seguro para Devin CLI, Claude Code e Codex (`inventory.rs`)

**Files:**
- Modify: `src-tauri/src/acp/inventory.rs`

**Interfaces:**
- Consumes: `AcpHarnessConfig`, `AgentProvider`, `providers::is_devin_cloud`.
- Produces:
  - `pub struct Inventory { pub provider: AgentProvider, pub skills: Option<Vec<Skill>>, pub servers: Option<Vec<Server>> }`
  - `pub fn supported(config: &AcpHarnessConfig) -> bool` (true para `Devin` local fora de `--cloud`, `ClaudeCode` e `Codex`; false para `mock` e `Custom`)
  - `pub async fn load(config: &AcpHarnessConfig, cwd: &str) -> Inventory`

- [x] **Step 1: Escrever testes unitários falhando em `src-tauri/src/acp/inventory.rs`**

Adicionar testes (usando `tempdir` para repo + `home` simulado e helper interno `load_claude_from(repo, home)` / `load_codex_from(repo, home)`):
1. `supported`: `true` para `Devin` local, `ClaudeCode` e `Codex`; `false` para `use_mock_agent: true`, `Devin --cloud`, `Custom`.
2. **Claude Code**: descobre skills em `<repo>/.claude/skills/*/SKILL.md`, `<repo>/.agents/skills/*/SKILL.md`, `<home>/.claude/skills/*/SKILL.md`, `<home>/.agents/skills/*/SKILL.md` (lendo `name:` do frontmatter YAML ou nome da pasta); descobre servidores em `<repo>/.mcp.json` e `<home>/.claude.json` (global + `projects[cwd].mcpServers`), aplicando `disabledMcpjsonServers` de `<repo>/.claude/settings.json` e `.claude/settings.local.json`.
3. **Codex**: descobre skills em `<repo>/.agents/skills/*/SKILL.md`, `<repo>/.codex/skills/*/SKILL.md`, `<home>/.agents/skills/*/SKILL.md`, `<codex_home>/skills/*/SKILL.md`; descobre servidores de `[mcp_servers.<nome>]` (inclusive nomes entre aspas e subtabelas `[mcp_servers.<nome>.env]` que devem ser ignoradas!) em `<repo>/.codex/config.toml` e `<codex_home>/config.toml`, inferindo `transport` (`"stdio"` se `command = ...`, `"http"` se `url = ...`) e `enabled` (`false` se `enabled = false`).
4. **Segurança e robustez *(Review Focus #4)***: symlink apontando para fora do repo/home é ignorado; arquivo >1 MiB é ignorado; JSON/TOML malformado não derruba a descoberta das demais fontes; a serialização JSON final **não contém** nenhuma string `"PRIVATE"` vinda de `command`, `args`, `env`, `url`, `headers`, `http_headers` ou caminhos absolutos.

- [x] **Step 2: Rodar testes para confirmar falha**

Run: `cargo test --manifest-path .worktrees/multi-agent-acp/src-tauri/Cargo.toml --locked --lib acp::inventory::`
Expected: FAIL.

- [x] **Step 3: Implementar descoberta multi-provedor em `src-tauri/src/acp/inventory.rs`**

- Manter a implementação CLI existente para `AgentProvider::Devin`.
- Implementar leitor seguro de arquivos limitados (`read_bounded_file`: checa `symlink_metadata`, verifica `canonicalize().starts_with(allowed_root)` e limita leitura a 1 MiB) + extrator de `name:` em frontmatter YAML de `SKILL.md` (limitado a 512 entradas por raiz).
- Implementar parser dedicado mínimo para tabelas `[mcp_servers.<nome>]` em `config.toml` do Codex (respeitando comentários `#`, subtabelas `.env` / `.http_headers` ignoradas, chaves `command`, `url`, `enabled` e nunca armazenando valores de segredos).
- Executar descoberta passiva de disco em `tokio::task::spawn_blocking` dentro de `load`.

- [x] **Step 4: Rodar testes da Task 4 para confirmar aprovação**

Run: `cargo test --manifest-path .worktrees/multi-agent-acp/src-tauri/Cargo.toml --locked --lib acp::inventory::`
Expected: PASS.

---

### Task 5: Orquestração Rust — `WorkspaceSnapshot`, `code_browser`, `template_studio`, `mock_agent` e comandos IPC em `lib.rs`

**Files:**
- Modify: `src-tauri/src/workspace/mod.rs`
- Modify: `src-tauri/src/browser/code_browser.rs:200-206`, `600-615`
- Modify: `src-tauri/src/workspace/template_studio.rs:95-145`
- Modify: `src-tauri/src/acp/mock_agent.rs`
- Modify: `src-tauri/src/acp/mock_preview.rs`
- Modify: `src-tauri/src/lib.rs:945-1280`, `1580-1615`
- Modify: `src-tauri/src/prompt_tests.rs`

**Interfaces:**
- Consumes: `providers::*`, `config_store::{AdapterTrustStore, ConfigStore}`, `AcpClientManager::{connect_with_servers, send_prepared_prompt, set_config_option}`, `acp::inventory::*`.
- Produces (contratos IPC Tauri):
  - `WorkspaceSnapshot`: substitui `devin_detected`/`devin_path` por `pub detected_agents: Vec<DetectedAgent>`.
  - `update_acp_config(config: AcpHarnessConfig) -> AppResult<AcpConfigUpdate>` onde `AcpConfigUpdate { config: AcpHarnessConfig, detected_agents: Vec<DetectedAgent>, reconnect: bool, reset_preview: bool }`.
  - `acp_set_config_option(mode: Mode, config_id: String, value: Value) -> AppResult<AcpConfigOptionUpdate>` onde `AcpConfigOptionUpdate { session: AcpSessionInfo, config: Option<AcpHarnessConfig> }`, registrado em `tauri::generate_handler!`.

- [x] **Step 1: Escrever/atualizar testes Rust falhando em `workspace/mod.rs`, `code_browser.rs`, `mock_agent.rs`, `prompt_tests.rs` e `lib.rs`**

Adicionar/atualizar testes verificando:
1. `code_browser::tests::simulator_and_cloud_never_receive_the_local_browser`: `can_share` retorna `true` para `Devin` local, `ClaudeCode`, `Codex` e `Custom`, e `false` para `use_mock_agent: true` e `Devin` com `--cloud` (e `true` se `Custom` tiver `--cloud` ou não interferir em Claude/Codex).
2. `mock_agent.rs`: responde `session/set_config_option` para `model` atualizando `configOptions` e recusa `configId` desconhecido com `-32602`; `agentInfo.name` é `"figmify-acp-simulator"`.
3. `workspace/mod.rs`: `WorkspaceState::empty_with(config_store, trust_store)` carrega config salva (rebaixando `Bypass` → `Manual` e descartando `env`), e sem config salva escolhe o primeiro adaptador nativo disponível ou cai no simulador sem acionar `npx`.
4. `lib.rs` (`acp_set_config_option` via função interna testável `set_session_config_option` — *Review Focus #5*):
   - Recusa `config_id == "mode"`.
   - Recusa durante turno ativo (`state.turn` ocupado).
   - Em sessão real (não-mock, não-Devin-cloud), alterar `model` atualiza `workspace.acp_config.model`, grava em `ConfigStore` e retorna `config: Some(...)`.
   - Em sessão mock ou `Devin --cloud`, alterar `model` retorna `config: None` e não sobrescreve `ConfigStore`.
   - Alterar opção não-modelo (`effort`/`fast`) retorna `config: None` e mantém `acp_config.model` inalterado.

- [x] **Step 2: Rodar testes para confirmar falha**

Run: `cargo test --manifest-path .worktrees/multi-agent-acp/src-tauri/Cargo.toml --locked --lib`
Expected: FAIL (novos campos/assinaturas ainda não ligados).

- [x] **Step 3: Implementar integração em `workspace/mod.rs`, `code_browser.rs`, `template_studio.rs`, `mock_agent.rs`, `mock_preview.rs`, `lib.rs` e `prompt_tests.rs`**

- Em `workspace/mod.rs`: trocar `devin_detected`/`devin_path` por `detected_agents: Vec<DetectedAgent>`; manter `WorkspaceState::empty()` puro/determinístico para testes (usando `providers::detect_agents(&AdapterTrustStore::default_store())` sem ler o `acp-config-v1.json` real da máquina) e expor `WorkspaceState::for_desktop()` (chamado no boot em `lib.rs`) + `WorkspaceState::empty_with(config_store, trust_store)` para carregar `ConfigStore` e testar ambos deterministicamente.
- Em `code_browser.rs`: atualizar `can_share(config)` para `!config.use_mock_agent && !crate::acp::providers::is_devin_cloud(config)`.
- Em `template_studio.rs`: passar `Mode::Design` e `&AdapterTrustStore::default_store()` ao conectar o cliente do template (mantendo `config.reset_bypass()`).
- Em `mock_agent.rs` e `mock_preview.rs`: suportar `session/set_config_option` e neutralizar textos `"Devin"` → `"o agente"` / `"figmify-acp-simulator"`.
- Em `lib.rs`:
  - Em `update_acp_config`: se `config.approve_npx_fallback` for `true` e o provedor tiver pacote `npx` aplicável, gravar aprovação via `AdapterTrustStore::default_store().approve(pkg)` em `spawn_blocking`; limpar `approve_npx_fallback = false`; comparar `previous` vs `config` ignorando apenas `permission_mode` para `reset_preview`; gravar em `ConfigStore` via `spawn_blocking`; re-detectar `detected_agents` e retornar `AcpConfigUpdate`.
  - Em `acp_connect`: passar `mode` e `&AdapterTrustStore::default_store()` para `connect_with_servers`.
  - Em `acp_send_prompt` / `send_prompt`: passar `mode` para `send_prepared_prompt`.
  - Em `acp_inventory`: atualizar erro para `"Conecte um agente local compatível (Devin, Claude Code ou Codex) para consultar os recursos."`.
  - Adicionar `#[tauri::command] async fn acp_set_config_option(...)` e registrá-lo em `tauri::generate_handler!`.
- Atualizar `prompt_tests.rs` para a nova assinatura de `connect_with_servers`.

- [x] **Step 4: Rodar toda a suíte Rust (normal + `--ignored`) para confirmar aprovação**

Run: `cargo test --manifest-path .worktrees/multi-agent-acp/src-tauri/Cargo.toml --locked && cargo test --manifest-path .worktrees/multi-agent-acp/src-tauri/Cargo.toml --locked --lib -- --ignored`
Expected: PASS em todos os testes unitários, de integração e `--ignored`.

---

### Task 6: Camada pura TypeScript de provedores/sessão, tipos e wrappers IPC (`providers.ts`, `session.ts`, `types`, `tauri.ts`)

**Files:**
- Create: `src/agent/providers.ts`
- Modify: `src/types/index.ts`
- Modify: `src/lib/tauri.ts`
- Modify: `src/agent/session.ts`
- Modify: `tests/agent.test.mjs`

**Interfaces:**
- Consumes: contratos JSON `camelCase` produzidos pela Task 5.
- Produces:
  - Em `src/types/index.ts`:
    - `export type AgentProvider = "devin" | "claude_code" | "codex" | "custom";`
    - `export type AgentPermissionMode = "manual" | "edit" | "smart" | "bypass";`
    - `export interface DetectedAgent { provider: Exclude<AgentProvider, "custom">; ready: boolean; adapterPath: string | null; cliPath: string | null; usesNpxFallback: boolean; npxPackage: string | null; npxTrusted: boolean; }`
    - `export interface AgentInventory { provider: AgentProvider; skills: { name: string; provider: string | null; triggers: string[] }[] | null; servers: { name: string; transport: string | null; enabled: boolean | null }[] | null; }`
    - `export interface AcpConfigUpdate { config: AcpHarnessConfig; detectedAgents: DetectedAgent[]; reconnect: boolean; resetPreview: boolean; }`
    - `export interface AcpConfigOptionUpdate { session: AcpSessionInfo; config: AcpHarnessConfig | null; }`
    - `AcpHarnessConfig` com `provider?: AgentProvider` e `approveNpxFallback?: boolean`; `AcpSetting` com `optionType?: "select" | "boolean"`; `AcpSessionInfo.details.commands` com `description?: string | null`; `WorkspaceSnapshot` com `detectedAgents: DetectedAgent[]` (sem `devinDetected`/`devinPath`).
  - Em `src/lib/tauri.ts`:
    - `updateAcpConfig: (config: AcpHarnessConfig) => invoke<AcpConfigUpdate>("update_acp_config", { config })`
    - `acpInventory: (sessionId: string) => invoke<AgentInventory>("acp_inventory", { sessionId })`
    - `acpSetConfigOption: (mode: AgentMode, configId: string, value: string | boolean) => invoke<AcpConfigOptionUpdate>("acp_set_config_option", { mode, configId, value })`
  - Em `src/agent/providers.ts` (puro, Node strip-types):
    - `export const PROVIDERS` (metadados de `devin`, `claude_code`, `codex`, `custom`: rótulo, descrição curta, chave de env opcional, comando de login, label do inventário local)
    - `export function resolveProvider(config: Pick<AcpHarnessConfig, "provider" | "binary" | "args">): AgentProvider`
    - `export function binaryMatchesProvider(binary: string, provider: AgentProvider): boolean`
    - `export function presetConfig(provider: AgentProvider, previous: AcpHarnessConfig, detected?: DetectedAgent): AcpHarnessConfig`
    - `export function agentDisplayName(config: AcpHarnessConfig, session?: Pick<AcpSessionInfo, "connected" | "isMock" | "agentName">): string`
    - `export function canShareCodeBrowser(config: AcpHarnessConfig): boolean`
    - `export function supportsLocalInventory(config: AcpHarnessConfig): boolean`
  - Em `src/agent/session.ts`:
    - `permissionModesFor(provider: AgentProvider)` (descrições neutras/contextualizadas ao provedor, esclarecendo `workspace-write` no Codex e isolamento de Design)
    - `permissionSettings(config)` habilitado para `devin` local (fora de `--cloud`/`--sandbox`), `claude_code` e `codex`; desabilitado para `custom` e `mock`; preservando migração `--permission-mode` exclusiva do `Devin`.
    - `launchOptions(config)` retornando `{ provider, devin, cloud, model, agentType, process, permission, sandbox, fallback }` sem nunca expor segredos.
    - `isSkillCommand(cmd: { name: string; category: string | null })` reconhecendo `category === "skills"` ou nome iniciado por `"$"`.

- [x] **Step 1: Escrever testes falhando em `tests/agent.test.mjs`**

Adicionar testes cobrindo:
1. `resolveProvider` (explícito e inferido de `binary`/`args`), `binaryMatchesProvider` (ex.: `/opt/bin/claude-agent-acp` → `true` para `claude_code`, `outro-agente` → `false`), `agentDisplayName`, `canShareCodeBrowser`, `supportsLocalInventory`.
2. `permissionSettings` e `launchOptions` para `devin` (mantendo 100% dos casos existentes + migração `--permission-mode`), `claude_code` (`permissionMode` padrão `"manual"`, aceita `manual`/`edit`/`smart`/`bypass`, `model` refletido, `agentType: null`), `codex` (idem), e `custom` (`permission: null`, `args` preservados verbatim — *Review Focus #2*).
3. `isSkillCommand` para `{ name: "review", category: "Skills" }` e `{ name: "$frontend-design", category: null }`.

- [x] **Step 2: Rodar `pnpm test:agent` para confirmar falha**

Run: `pnpm --dir .worktrees/multi-agent-acp run test:agent`
Expected: FAIL (`providers.ts` ausente / novas asserções falhando).

- [x] **Step 3: Implementar `src/types/index.ts`, `src/lib/tauri.ts`, `src/agent/providers.ts` e `src/agent/session.ts`**

Implementar os tipos, wrappers IPC e funções puras exatamente conforme o bloco **Interfaces** acima, sem JSX e sem `enum` nos módulos de `src/agent/*.ts`.

- [x] **Step 4: Rodar `pnpm test` para confirmar aprovação**

Run: `pnpm --dir .worktrees/multi-agent-acp run test`
Expected: PASS em todas as suítes Node (`tests/*.test.mjs`).

---

### Task 7: Interface multi-agente (`SettingsDialog`, `SessionPanel`, `AgentPanel`, `useAgent`, `CodeBrowser`, `App` e limpeza de copy)

**Files:**
- Modify: `src/shell/SettingsDialog.tsx`
- Modify: `src/agent/SessionPanel.tsx`
- Modify: `src/agent/useAgent.ts`
- Modify: `src/agent/AgentPanel.tsx`
- Modify: `src/agent/CodeBrowser.tsx:55-80`
- Modify: `src/App.tsx:765-785`, `1355-1380`
- Modify: `src/design-system/TokensView.tsx`
- Modify: `src/design-system/DesignSystemsDialog.tsx`
- Modify: `src/agent/FastRefresh.tsx`
- Modify: `src/editor/CanvasViewport.tsx`

**Interfaces:**
- Consumes: `src/agent/providers.ts`, `src/agent/session.ts`, `api.acpSetConfigOption`, `api.updateAcpConfig`, `WorkspaceSnapshot.detectedAgents`.
- Produces:
  - `SettingsDialogProps`: substitui `devinDetected`/`devinPath` por `detectedAgents: DetectedAgent[]`.
  - `useAgent`: adiciona `setConfigOption: (configId: string, value: string | boolean) => Promise<void>` que chama `api.acpSetConfigOption(mode, configId, value)`, atualiza `session` e dispara callback `onConfigUpdated?.(config)` quando o backend devolver `config` persistido.
  - `SessionPanelProps`: recebe `setConfigOption` e renderiza seletor (`select`) / checkbox (`boolean`) para cada `AcpSetting` não-modo quando `connected && !busy`.

- [x] **Step 1: Atualizar `SettingsDialog.tsx` e `App.tsx`**

- Em `SettingsDialog.tsx`:
  - Adicionar grupo de seleção de provedor (`role="radiogroup"`, `aria-label="Agente de código"`) com as 4 opções: **Devin CLI**, **Claude Code**, **Codex** e **Personalizado**.
  - Ao trocar de provedor, aplicar `presetConfig(nextProvider, ...)` mantendo `attachMcpServer` e resetando `bypassConfirmed` e `npxConfirmed`.
  - Mostrar cartão de status do provedor selecionado a partir de `detectedAgents`:
    - `adapterPath != null`: badge verde `"Detectado: <caminho>"`.
    - `usesNpxFallback`: badge informativo `"Via npx (<npxPackage>)"` + indicação de CLI auxiliar (`cliPath ? "CLI local detectada" : "Sem CLI local — use chave de API ou faça login"`).
    - Se `usesNpxFallback && !npxTrusted && !binaryOverride`: exibir caixa de confirmação com o comando exato `npx -y <npxPackage>` e checkbox obrigatório (`"Confirmo executar <npxPackage> via npx"`) que envia `approveNpxFallback: true` ao salvar.
    - Caso nenhum adaptador nem `npx` esteja disponível: badge de aviso + dica do comando de instalação/executável.
  - Ao editar `Executável ACP` manualmente: se `binary.trim()` não estiver vazio e `!binaryMatchesProvider(binary, provider)`, alternar `provider` para `"custom"` (garantindo *Review Focus #2* e preservando o teste `outro-agente`).
  - Seletor `Modo de permissão` habilitado para `devin` (local), `claude_code` e `codex`, com descrições de `permissionModesFor(provider)` + nota de isolamento do modo Design + checkbox obrigatório para `Bypass`.
  - Campo de chave de API opcional contextualizado ao provedor (`WINDSURF_API_KEY`, `ANTHROPIC_API_KEY`, `CODEX_API_KEY`) para `devin`/`claude_code`/`codex` (oculto ou opcional neutro em `custom`), editando somente a chave do provedor ativo sem copiar/exibir outras chaves em `config.env`.
  - Campo `Modelo solicitado` ativo para todos os provedores (exceto mock e `Devin --cloud`), com rótulo adaptado (`Modelo solicitado` sem sugerir `--model` quando não é Devin); `Tipo de agente (--agent-type)` visível/ativo apenas para `Devin`.
- Em `App.tsx`: passar `detectedAgents={workspace.detectedAgents}` para `SettingsDialog`, atualizar `workspace.detectedAgents` no retorno de `handleSaveAcpConfig`, e passar `onAcpConfigChange` para `useAgent` (atualizando `workspace.acpConfig` quando `SessionPanel` persistir uma troca de modelo).

- [x] **Step 2: Atualizar `useAgent.ts`, `SessionPanel.tsx`, `AgentPanel.tsx` e `CodeBrowser.tsx`**

- Em `useAgent.ts`: adicionar `setConfigOption(configId, value)` chamando `api.acpSetConfigOption`, atualizando `sessionRevision` + `setSession(res.session)` e invocando `onConfigChange(res.config)` se `res.config` não for nulo.
- Em `SessionPanel.tsx`:
  - Em `OptionDetails`: quando `!isMode && !busy` (e houver `choices.length > 0` para `select`, ou `option.optionType === "boolean"`), renderizar controle interativo (`<select aria-label="Alterar <label>">` ou `<input type="checkbox">`) com estado de salvamento que chama `setConfigOption(option.id, nextValue)`. Manter a busca/lista de inspeção e exibir nota quando o modelo é persistido.
  - Em `LocalResources`: receber `provider` e renderizar título dinâmico (`Devin CLI local`, `Claude Code local`, `Codex local`) controlado por `supportsLocalInventory(config)`.
  - Em `Recursos da sessão`: usar `isSkillCommand` para listar skills (`/` ou `$`) e exibir `cmd.description` quando presente.
  - Em `Conexão`: exibir nome do provedor via `PROVIDERS[launch.provider].label`, mantendo badges específicos do Devin (`Local`/`Cloud`, `Processo`, `Sandbox`) apenas quando `launch.devin`.
- Em `AgentPanel.tsx`: usar `agentDisplayName(config, session)` no cabeçalho, chips e empty state (inclusive na área `tokens`).
- Em `CodeBrowser.tsx`: substituir `!config.useMockAgent && !config.args.includes("--cloud")` por `canShareCodeBrowser(config)`.

- [x] **Step 3: Neutralizar referências hardcoded a "Devin" em `TokensView.tsx`, `DesignSystemsDialog.tsx`, `FastRefresh.tsx` e `CanvasViewport.tsx`**

Usar os rótulos neutros fixados (alinhados à Task 8):
- `DesignSystemsDialog.tsx`: `"Gerenciar tokens com o agente"`.
- `TokensView.tsx`: `"Configurar com agente"` / `"Ocultar agente"`, `aria-label="Proposta de tokens do agente"`, `"Proposta de configuração do agente ACP"`, `"Inferir mapeamento com o agente"`, removendo menções hardcoded a `"Devin"`.
- `AgentPanel.tsx`: `"Configure tokens com o agente"` na aba `tokens`, e `agentDisplayName(config, session)` no cabeçalho do chat.
- `FastRefresh.tsx` e `CanvasViewport.tsx`: `"edições do agente"` / `"✦ Agente"` (ou `agentDisplayName`).

- [x] **Step 4: Validar compilação TypeScript + Vite build**

Run: `pnpm --dir .worktrees/multi-agent-acp run build`
Expected: PASS (`tsc && vite build` com 0 erros).

---

### Task 8: Testes E2E do Studio, harness `CLAUDE.md`, documentação e validação CI completa

**Files:**
- Modify: `tests/studio/tauri.mjs`
- Modify: `tests/studio/navigation.spec.mjs`
- Modify: `tests/studio/tokens.spec.mjs`
- Create: `CLAUDE.md`
- Modify: `docs/code-e-agente.md`
- Modify: `docs/product-decisions.md`
- Modify: `README.md`
- Modify: `AGENTS.md`
- Modify: `src-tauri/src/acp/AGENTS.md`
- Modify: `src-tauri/src/mcp_server/AGENTS.md`
- Modify: `src/agent/AGENTS.md`
- Modify: `src/design-system/AGENTS.md`

**Interfaces:**
- Consumes: toda a aplicação construída nas Tasks 1–7.
- Produces: suíte Playwright + harness documental + `CLAUDE.md` 100% íntegros.

- [x] **Step 1: Atualizar o mock IPC em `tests/studio/tauri.mjs`**

- Adicionar `detectedAgents` padrão ao `workspace` (Devin instalado, Claude Code via `npx` não aprovado ainda + `claude` CLI detectada, Codex via `npx` não aprovado + `codex` CLI detectada — configurável via `window.detectedAgents`).
- Atualizar `update_acp_config` para processar `approveNpxFallback` (marcando `npxTrusted: true` no agente correspondente), computar `resetPreview` comparando provider/binary/args/model/useMockAgent/attachMcpServer (ignorando `permissionMode`), e retornar `{ config, detectedAgents, reconnect: true, resetPreview }`.
- Adicionar handler explícito `case "acp_set_config_option":` simulando atualização de `session.details.options`, recusando `configId === "mode"`, atualizando `workspace.acpConfig.model` quando `configId === "model"` e retornando `{ session, config }`.
- Atualizar `acp_inventory` para retornar `{ provider, servers: [], skills: [] }` e `session()` para incluir `choices` em `model` e opção `effort`/`fast` para testar troca inline.

- [x] **Step 2: Atualizar e adicionar testes Playwright em `tests/studio/navigation.spec.mjs` e `tests/studio/tokens.spec.mjs`**

- Atualizar seletores de `Modo de permissão` (agora neutro `"Modo de permissão"`) em `navigation.spec.mjs` e os seletores neutros em `tokens.spec.mjs` (`"Gerenciar tokens com o agente"`, `"Configurar com agente"`, `"Configure tokens com o agente"`, `"Proposta de tokens do agente"`), preservando todos os cenários existentes de Devin (confirmação de Bypass, migração de `--permission-mode`, troca para `outro-agente` virando `Custom` sem `permissionMode`, preservação do navegador ao trocar somente permissão, e fluxo completo de Tokens).
- Adicionar novos testes E2E cobrindo:
  1. **Seleção de Claude Code e Codex com confirmação única de `npx`:** selecionar Claude Code exige marcar o checkbox de confirmação do pacote pinado `@agentclientprotocol/claude-agent-acp@0.119.2`, salva com `provider: "claude_code"`, `approveNpxFallback: true` e `permissionMode: "manual"`, e na abertura seguinte já mostra o pacote aprovado sem pedir nova confirmação; testar também Codex com `Bypass` + confirmação obrigatória.
  2. **Troca inline de modelo no `SessionPanel` com persistência:** conectar em Code, abrir **Sessão ACP**, alterar o modelo inline, verificar que `acp_set_config_option` foi chamado, que o cabeçalho/barra da sessão reflete o novo modelo e que abrir **Configurar** já mostra o novo modelo persistido.
  3. **Rótulos neutros:** conectado com Claude Code ou Codex, verificar que cabeçalho do chat, aba **Tokens** e **Sessão ACP** não exibem `"Devin"`.

- [x] **Step 3: Criar `CLAUDE.md` e atualizar documentação e `AGENTS.md`**

- Criar `CLAUDE.md` na raiz da worktree referenciando `@AGENTS.md` (instruindo Claude Code a seguir `AGENTS.md`, os `AGENTS.md` locais de cada módulo e as skills em `.agents/skills/`).
- Atualizar `docs/code-e-agente.md` (seções de conexão ACP, adaptadores Claude Code e Codex, fallback `npx` com confiança por hash, permissões e isolamento do modo Design, troca inline de opções na sessão, inventário local dos 3 provedores).
- Atualizar `docs/product-decisions.md` (contratos de agentes ACP multi-provedor, permissões/isolamento Design e persistência sem segredos/`Bypass`).
- Atualizar `README.md`, `AGENTS.md` e os `AGENTS.md` de módulo (`src-tauri/src/acp/AGENTS.md`, `src-tauri/src/mcp_server/AGENTS.md`, `src/agent/AGENTS.md`, `src/design-system/AGENTS.md`) mantendo cada `AGENTS.md` abaixo de 12.000 bytes e todos os links válidos.

- [x] **Step 4: Rodar validação completa (`pnpm test:ci` e Semgrep se disponível)**

Run:
```bash
pnpm --dir .worktrees/multi-agent-acp install --frozen-lockfile
pnpm --dir .worktrees/multi-agent-acp run test:ci
```
*(Se `uv` estiver disponível no ambiente, rodar também `pnpm --dir .worktrees/multi-agent-acp run test:semgrep && pnpm --dir .worktrees/multi-agent-acp run lint:semgrep`.)*

Expected:
- `pnpm check:harness`: `✓ Harness íntegro` com paridade 100% de comandos IPC.
- `pnpm test`: todos os testes Node passando.
- `pnpm test:studio`: build limpo + todos os testes Playwright passando nos viewports configurados.
- `pnpm test:rust` + `cargo test --lib -- --ignored`: todos os testes Rust passando.
