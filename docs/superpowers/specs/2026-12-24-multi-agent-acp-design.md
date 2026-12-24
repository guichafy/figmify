# Integração ACP Multi-Agente: Devin CLI, Claude Code e Codex

- **Data:** 24/12/2026
- **Worktree / Branch:** `.worktrees/multi-agent-acp` (`feat/multi-agent-acp`, a partir de `main` `33fbc6b`)
- **Situação:** proposta, aguardando aprovação. Nada deste documento foi implementado ainda.

As decisões marcadas com **(proposta)** são recomendações minhas para manter o desenho completo e ainda podem ser ajustadas por você antes de passarmos ao plano de implementação.

---

## 1. Intenção e motivação

Hoje o Figmify já usa o Agent Client Protocol (**ACP v1** sobre `stdio`), mas sua experiência de ponta a ponta assume o **Devin CLI** (`devin acp`) na detecção do executável, nas flags de inicialização, nas permissões, no inventário local de skills/MCPs, nos metadados da sessão e nos textos da interface.

Usuários do Figmify frequentemente já possuem assinatura ou contrato em um dos três principais harnesses de código do mercado — **Devin CLI**, **Claude Code** ou **Codex**. O objetivo desta evolução é atender todos esses usuários com **paridade de primeira classe** e **reuso arquitetural**: a pessoa escolhe o harness que já usa, aproveita o login local da sua CLI (ou API key) e obtém todos os recursos do Figmify — edição do Canvas via MCP, implementação em Code, navegador Chrome compartilhado com DevTools MCP e comparação visual 1×, Tokens do Design System, Fast Refresh, geração de templates, skills aprendidas do projeto, inventário local e permissões seguras — sem bifurcar o cliente ACP nem o servidor MCP por fornecedor.

---

## 2. Objetivos

1. **Suporte de primeira classe a 3 provedores + modo personalizado:** **Devin CLI** (`devin acp`), **Claude Code** (`claude-agent-acp` / `@agentclientprotocol/claude-agent-acp`) e **Codex** (`codex-acp` / `@agentclientprotocol/codex-acp`), preservando também a opção **Personalizado** (qualquer executável ACP v1) e o **Simulador local**.
2. **Reuso arquitetural por registro declarativo:** manter um único cliente ACP (`AcpClientManager`), um único servidor MCP embutido (`mcp_server`), um único motor de turnos/skills/prévias e uma única UI, concentrando especificidades de cada provedor em um registro único (`src-tauri/src/acp/providers.rs` e espelho puro `src/agent/providers.ts`).
3. **Onboarding sem atrito com segurança (Abordagem A):** detectar automaticamente os três harnesses na máquina; para Claude Code e Codex, usar o adaptador local no `PATH` quando presente e oferecer fallback para `npx` com versão fixada (com confirmação explícita única), injetando `CLAUDE_CODE_EXECUTABLE` / `CODEX_PATH` para reaproveitar o login local do usuário.
4. **Paridade completa de MCPs:** compatibilizar negociação de `protocolVersion` (spec MCP `2025-11-25`) e schemas de ferramentas (sem `oneOf` incompatível com Codex/OpenAI) no servidor MCP do Figmify, garantindo também o funcionamento do Chrome DevTools MCP compartilhado nos três agentes locais.
5. **Paridade de skills e inventário local:** garantir que as skills aprendidas do Figmify (`skills.rs`) funcionem com a mesma confiabilidade nos três agentes e estender o inventário local da sessão (`inventory.rs`) para listar skills e MCPs configurados localmente no **Devin CLI**, **Claude Code** e **Codex** sem jamais vazar segredos, argumentos, URLs ou caminhos absolutos.
6. **Segurança e isolamento equivalentes nos três agentes:** habilitar o seletor de modos de permissão (`Manual`, `Edit`, `Smart`, `Bypass`) para os três agentes locais, reforçar o bloqueio de escrita no repositório durante turnos de **Canvas & IR (Design)** (inclusive para ferramentas nativas de Claude Code e Codex) e proteger `.claude` e `.codex` em `acp/files.rs`.
7. **Interface e mensagens neutras:** refletir dinamicamente o agente ativo em configurações, chat, sessão, tokens, Fast Refresh, histórico de edições do Canvas e erros de autenticação.

---

## 3. Fora do escopo

- **Agentes diferentes simultâneos por área (`Canvas` vs `Code`) ou por projeto:** mantém o modelo atual de um agente ativo configurável para o aplicativo (trocável a qualquer momento em Configurações).
- **Empacotar os adaptadores ACP no instalador Tauri:** descartado pela escolha da Abordagem A (evita inflar o bundle e lidar com binários nativos multiplataforma do `codex-acp`).
- **Migração para ACP v2 completo ou MCP-over-ACP (`"type": "acp"`):** mantemos ACP v1 (`protocolVersion: 1`) sobre stdio com `mcpServers` stdio (já com caminhos absolutos, compatível com a exigência futura do v2).
- **Instalação global automática (`npm install -g`) pelo aplicativo:** o app não modifica o ambiente global do usuário; usa binário existente ou `npx` sob confirmação.
- **Alteração de identificadores persistidos do Figmify:** `dev.figmify.app`, `.figmify/`, `figmify.connect.json`, chaves `figmify.*` e metadados `figmify` no `.fig` permanecem inalterados.
- **Adicionar um quarto provedor além dos três + `Personalizado`:** a arquitetura de registro facilitará extensões futuras, mas esta entrega foca em Devin CLI, Claude Code e Codex.

---

## 4. O que tornaria o resultado ruim (Anti-goals)

- Quebrar fluxos já consolidados do **Devin CLI** (`--cloud`, `--sandbox`, `--process-model`, migração de `--permission-mode`, simulador local).
- Um turno de **Canvas & IR (Design)** conseguir editar arquivos do repositório ou executar comandos de shell por meio das ferramentas nativas do Claude Code (`Edit`/`Write`/`Bash`) ou do Codex (`apply_patch`/shell).
- Executar `npx` e baixar pacotes da internet silenciosamente sem ciência ou confirmação do usuário.
- Vazar chaves de API (`WINDSURF_API_KEY`, `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `CODEX_API_KEY`), tokens da ponte MCP, argumentos de inicialização, URLs ou headers de MCPs em logs, UI, persistência em disco ou testes.
- Persistir `Bypass` entre reinícios do aplicativo, trocas de repositório ou geração de templates.
- Exibir textos "Devin" em botões, erros, histórico Undo/Redo ou banners quando o usuário está operando com Claude Code ou Codex.
- Ferramentas MCP do Figmify falharem no Codex ou no Claude Code por versão de protocolo fixa (`2024-11-05`) ou `oneOf` no `inputSchema`.

---

## 5. Restrições e invariantes do projeto

- **Figma 100% offline:** zero chamadas à API do Figma.
- **Sessões Canvas e Code isoladas:** clientes `ManagedAppState::design` e `ManagedAppState::code`, históricos (`dev.figmify.app/chats-v1`), permissões e pontes MCP continuam independentes, com no máximo um turno ativo por vez (`ManagedAppState::turn`).
- **Ponte MCP e privilégios:** ponte de Canvas só aceita escrita enquanto `canvas_write` estiver ativo durante um turno de Design; ponte de Code é estritamente somente leitura + `compare_preview_to_figma` no escopo do gate visual.
- **Segurança de arquivos:** todo caminho relativo ao repositório continua passando por `src-tauri/src/acp/files.rs` (sem travessia, sem symlinks, gravação atômica).
- **Compatibilidade Node strip-types:** módulos puros de `src/agent/` (incluindo o novo `src/agent/providers.ts` e `src/agent/session.ts`) não usam JSX nem `enum` TypeScript, usam `import type` e extensão `.ts` nos imports relativos para rodarem direto em `tests/agent.test.mjs`.
- **Paridade IPC e Semgrep:** todo comando Tauri novo/alterado mantém paridade entre `src-tauri/src/lib.rs`, `src/lib/tauri.ts` e `tests/studio/tauri.mjs` (`pnpm check:harness`); `invoke`/`listen` vivem exclusivamente em `src/lib/tauri.ts`; comandos Tauri com I/O são `async` com `spawn_blocking`.
- **Testes determinísticos e offline no CI:** toda a validação em `pnpm test:ci` deve rodar sem CLIs externas, sem rede e sem credenciais.

---

## 6. Abordagens consideradas

Todas as abordagens compartilham o mesmo núcleo ACP v1 unificado + registro declarativo de provedores, diferindo na forma de entregar e iniciar os adaptadores ACP de Claude Code e Codex:

### Abordagem A — Núcleo ACP unificado + resolução híbrida de adaptador (binário local → fallback `npx`) *(Escolhida)*
- Usa o adaptador já instalado no `PATH` (`claude-agent-acp` / `codex-acp`); quando ausente e o usuário possui Node/`npx`, inicia via `npx -y` com **versão fixada** do pacote oficial `@agentclientprotocol/*` após confirmação explícita única, injetando `CLAUDE_CODE_EXECUTABLE` / `CODEX_PATH` sempre que `claude` ou `codex` estiver instalado localmente (ou permitindo operar apenas com chave de API).
- **Trade-offs:** melhor equilíbrio entre onboarding fluido para quem já tem `claude`/`codex` contratados (ou apenas API key), leveza do instalador Tauri e controle de segurança/versão. Depende de rede apenas na primeira execução sem adaptador global.

### Abordagem B — Adaptadores empacotados no bundle Tauri (como `chrome-devtools-mcp`)
- Copia os adaptadores a partir de `node_modules` via `bundle.resources` em `src-tauri/tauri.conf.json`.
- **Trade-offs:** funciona 100% offline com versão pinada no app, mas aumenta significativamente o peso do instalador, exige manutenção frequente de releases e complica empacotamento cross-platform (especialmente pelos binários nativos do `codex-acp`). Descartada.

### Abordagem C — Somente adaptadores pré-instalados no `PATH` (sem `npx`, sem bundle)
- Exige que o usuário instale manualmente `claude-agent-acp` ou `codex-acp` antes de conectar.
- **Trade-offs:** menor superfície de execução, porém cria atrito desnecessário no onboarding de usuários que já têm Claude Code ou Codex instalados. Descartada.

---

## 7. Desenho detalhado

### 7.1 Registro declarativo de provedores e modelo de configuração

Criar `src-tauri/src/acp/providers.rs` no backend e o espelho puro `src/agent/providers.ts` no frontend com quatro provedores explícitos:

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentProvider {
    #[default]
    Devin,
    ClaudeCode,
    Codex,
    Custom,
}
```

#### Evolução de `AcpHarnessConfig` (`src-tauri/src/acp/protocol.rs`)
- Adiciona `#[serde(default)] pub provider: Option<AgentProvider>` (quando `None` em payloads legados/testes, infere automaticamente pelo `binary`/`args`: `devin` + `acp` → `Devin`, `claude-agent-acp` / `claude-code-acp` → `ClaudeCode`, `codex-acp` → `Codex`, demais → `Custom`).
- **Resolução guiada pelo provedor em tempo de conexão `(proposta)`:**
  - Para os presets **Claude Code** e **Codex**, `binary` fica vazio (`""`) e `args` guarda apenas argumentos extras do usuário quando o usuário não sobrescreveu o executável. No momento da conexão, `providers.rs` resolve automaticamente: (1) adaptador nativo no `PATH`/`bin` conhecido → (2) fallback `npx -y` com a versão pinada aprovada em `acp-adapter-trust-v1.json`. Assim, atualizações futuras da versão pinada no Figmify re-disparam automaticamente a confirmação de confiança, e instalar `claude-agent-acp` ou `codex-acp` localmente promove o usuário automaticamente sem regravar `acp-config-v1.json`.
  - Para **Devin CLI**, preserva `binary: "devin"` (ou caminho detectado) e `args: ["acp", ...]` para total retrocompatibilidade com testes e migração de `--permission-mode`.
  - **Sobrescrita manual de `Executável ACP` em `SettingsDialog` `(proposta)`:** se o usuário informar um caminho manual cujo nome de arquivo corresponde ao adaptador conhecido (`devin`, `claude-agent-acp`, `claude-code-acp`, `codex-acp`), preserva o `provider` selecionado (mantendo seus modos, isolamento de Design e inventário). Se informar qualquer outro binário (ex.: `outro-agente`), alterna automaticamente `provider` para `Custom`, garantindo que executáveis desconhecidos nunca recebam `_meta`, modos ou inventário de outro provedor.
- Mantém `binary`, `args`, `permission_mode`, `model`, `agent_type` (exclusivo do Devin), `use_mock_agent`, `attach_mcp_server` e `env`.
- Adiciona `#[serde(default)] pub approve_npx_fallback: bool` apenas no payload de salvamento/confirmação para registrar a aprovação do pacote pinado em `acp-adapter-trust-v1.json` (sem persistir aprovação genérica sem hash).

#### Especificação por provedor

| Dimensão | Devin CLI (`devin`) | Claude Code (`claude_code`) | Codex (`codex`) | Personalizado (`custom`) |
| --- | --- | --- | --- | --- |
| **Binário nativo procurado** | `devin` | `claude-agent-acp` (e fallback de detecção `claude-code-acp`) | `codex-acp` | Informado pelo usuário |
| **CLI auxiliar procurado** | — | `claude` | `codex` | — |
| **Fallback via `npx`** | Não se aplica | `npx -y @agentclientprotocol/claude-agent-acp@0.119.2` | `npx -y @agentclientprotocol/codex-acp@2.16.1` | Não se aplica |
| **Env injetada (se detectada e ausente)** | — | `CLAUDE_CODE_EXECUTABLE=<claudePath>` | `CODEX_PATH=<codexPath>` | — |
| **API key opcional na UI** | `WINDSURF_API_KEY` | `ANTHROPIC_API_KEY` | `CODEX_API_KEY` *(ou `OPENAI_API_KEY`)* | — |
| **Dica de login local** | `devin auth login` | `claude login` | `codex login` | Verifique a CLI configurada |
| **Flags de modelo/tipo no argv** | `--model`, `--agent-type` (somente local, fora de `--cloud`) | Nenhuma (negociado via ACP) | Nenhuma (negociado via ACP) | Nenhuma (`args` preservados literalmente) |
| **Chrome DevTools MCP** | Sim (exceto `--cloud`) | Sim | Sim | Sim |

> **Observação sobre caminhos de detecção:** procurar em `PATH` + diretórios usuais do macOS/Unix (`~/.local/bin`, `/opt/homebrew/bin`, `/usr/local/bin`, `~/.devin/bin`, `~/.claude/local`, `~/.npm-global/bin`, diretório do `node` ativo) e executáveis `.exe`/`.cmd` no Windows.

#### Confirmação única do fallback `npx` **(proposta)**
- Seguir exatamente o mesmo padrão de segurança de `src-tauri/src/dev_server/trust.rs`:
  - Armazenar aprovações em `<data_local_dir>/dev.figmify.app/acp-adapter-trust-v1.json` contendo apenas `{ packageSpecHash (SHA-256), approvedAt }` (sem caminhos locais).
  - **Independência da CLI auxiliar `(proposta)`:** o fallback `npx` fica disponível sempre que `npx` (Node.js) estiver presente — mesmo sem `claude` ou `codex` pré-instalado no `PATH` — pois ambos os pacotes `@agentclientprotocol/*` funcionam também com chave de API (`ANTHROPIC_API_KEY` / `CODEX_API_KEY`). Quando `claude` ou `codex` estiver instalado localmente, o Figmify injeta `CLAUDE_CODE_EXECUTABLE` ou `CODEX_PATH` para reaproveitar a assinatura local; quando não estiver, a UI exibe aviso claro indicando que será necessário login local ou chave de API.
  - Quando o usuário escolhe **Claude Code** ou **Codex**, o adaptador local não está instalado e `npx` está disponível, `SettingsDialog` mostra claramente o pacote exato e a versão pinada (`@agentclientprotocol/claude-agent-acp@0.119.2` ou `@agentclientprotocol/codex-acp@2.16.1`) e exige confirmação explícita na primeira vez antes de liberar o salvamento.
  - Se o adaptador já estiver instalado localmente no `PATH`, nenhuma confirmação `npx` é necessária e o binário local é usado diretamente.
  - Se a versão pinada do pacote mudar em uma atualização futura do Figmify, o hash muda e o app pede nova confirmação.

#### Detecção de agentes e `WorkspaceSnapshot` **(proposta)**
- Substituir a visão restrita `devinDetected`/`devinPath` por um resumo estruturado de todos os agentes detectados em `WorkspaceSnapshot`:
  ```ts
  export interface DetectedAgent {
    provider: "devin" | "claude_code" | "codex";
    ready: boolean;                // adaptador nativo instalado OU npx disponível
    adapterPath: string | null;    // caminho de devin / claude-agent-acp / codex-acp
    cliPath: string | null;        // caminho de claude / codex (quando aplicável)
    usesNpxFallback: boolean;      // true se adapterPath == null e npx disponível
    npxPackage: string | null;     // ex.: "@agentclientprotocol/claude-agent-acp@0.119.2"
    npxTrusted: boolean;           // já aprovado em acp-adapter-trust-v1.json
  }
  ```
- **Migração limpa sem legado `(proposta)`:** remover `devinDetected` e `devinPath` de `WorkspaceSnapshot` (atualizando `src/types/index.ts`, `src/App.tsx`, `src/shell/SettingsDialog.tsx` e `tests/studio/tauri.mjs`), seguindo a decisão de produto de não carregar fallbacks legados antes do lançamento.

#### Persistência local da configuração do agente **(proposta)**
- Salvar automaticamente ao concluir `update_acp_config` em `<data_local_dir>/dev.figmify.app/acp-config-v1.json` (gravação atômica via `tempfile` + `persist`, permissão privada `0600` no Unix).
- **O que é salvo:** `provider`, `binary`, `args`, `model`, `agentType`, `permissionMode` (sempre convertendo `Bypass` → `Manual` antes de gravar!), `useMockAgent`, `attachMcpServer`.
- **O que NUNCA é salvo em disco:** `env` (chaves de API / tokens) e `permissionMode: "bypass"`.
- **Inicialização no arranque (`WorkspaceState::empty`):**
  1. Se `acp-config-v1.json` existir e for válido, carrega-o (rebaixando `Bypass` para `Manual` e re-validando a resolução em tempo de conexão sem travar a abertura).
  2. Se não existir arquivo salvo, escolhe automaticamente o primeiro provedor com **adaptador nativo instalado** (`adapterPath != null`) na ordem `Devin` → `ClaudeCode` → `Codex`; se nenhum adaptador nativo estiver instalado, inicia em **Simulador local** (nunca dispara `npx` sem consentimento explícito) e mostra nas configurações os harnesses detectados (com ou sem CLI local).

---

### 7.2 Protocolo ACP v1, permissões e isolamento de Design (`client.rs`, `details.rs`)

#### Capacidades e `session/new` por área (`Mode::Design` vs `Mode::Code`)
Passar explicitamente `area: Mode` (em vez de inferir apenas do prefixo de texto do prompt, resolvendo inclusive a dívida #10 da análise técnica) para `connect_with_servers` e `send_prepared_prompt`:

1. **`initialize` e `authenticate` (ACP v1):**
   - `protocolVersion: 1`
   - `clientCapabilities.fs.readTextFile: true`
   - `clientCapabilities.fs.writeTextFile`: **`false` em `Mode::Design`**, **`true` em `Mode::Code`**
   - `clientCapabilities.terminal: false`
   - `clientCapabilities.session.configOptions.boolean: {}`
   - **Handshake `authenticate` para chave de API (Codex):** ler apenas os IDs de `init_res["authMethods"]` (sem encaminhar metadados sensíveis). Se `provider == Codex`, uma chave `CODEX_API_KEY` ou `OPENAI_API_KEY` estiver configurada em `config.env`, e `authMethods` anunciar `"api-key"`, chamar `authenticate` com `{"methodId": "api-key"}` antes de `session/new` (o `codex-acp` lê a chave diretamente do ambiente do subprocesso, sem trafegar a chave no JSON-RPC; o log de transporte registra apenas `#N authenticate`).

2. **`session/new` e verificação de bootstrap dos MCPs:**
   - `cwd`: diretório canônico do repositório alvo.
   - `mcpServers`: array ACP v1 `stdio` sem campo `type` (`{ name, command: <caminho absoluto>, args, env: [{ name, value }] }`):
     - `figmify`: sempre quando `attach_mcp_server == true` (ponte ao vivo ou snapshot somente leitura; `--read-only` em `Mode::Code`).
     - `chrome-devtools`: somente em `Mode::Code` quando o navegador está compartilhado e o agente é local (fora do simulador e fora de `Devin --cloud`).
   - `_meta` específico por provedor (quando aplicável):
     - **Claude Code:**
       - Em `Mode::Design`:
         ```json
         {
           "claudeCode": {
             "options": {
               "allowDangerouslySkipPermissions": false,
               "disallowedTools": ["Bash", "Edit", "Write", "NotebookEdit"]
             }
           }
         }
         ```
       - Em `Mode::Code` quando `permission_mode != Some(PermissionMode::Bypass)`:
         ```json
         {
           "claudeCode": {
             "options": {
               "allowDangerouslySkipPermissions": false
             }
           }
         }
         ```
     - **Codex:**
       - Passar `_meta: { "mcpStartupAwaitTimeoutMs": 5000 }` para aguardar o bootstrap dos servidores MCP e receber relatórios imediatos `mcp__<server>__startup` caso algum servidor falhe.
       - Em `Mode::Design`, injetar `INITIAL_AGENT_MODE=read-only` no processo filho (além da confirmação via ACP pós-`session/new`).
   - **Tratamento de falhas `mcp__<server>__startup` durante `session/new` `(proposta)`:**
     - Capturar em `early_updates` (enquanto `!state.info.connected`) qualquer `tool_call`/`tool_call_update` com `status == "failed"` e `title` igual a `mcp__figmify__startup` ou `mcp__chrome-devtools__startup`.
     - Se `mcp__figmify__startup` falhar: marcar `mcp_attached = false` e `mcp_live = false`; em `Mode::Design` (onde o MCP ao vivo é obrigatório), falhar `acp_connect` com erro claro; em `Mode::Code`, concluir a conexão emitindo `AcpUiEvent::Error` avisando que o servidor MCP do Figmify não iniciou.
     - Se `mcp__chrome-devtools__startup` falhar: marcar `devtools_attached = false` e emitir `AcpUiEvent::Error` avisando que o Chrome DevTools MCP não iniciou, evitando falso positivo na interface.

#### Mapeamento de `PermissionMode` por provedor e área

| Modo no Figmify | Devin CLI (Code & Design) | Claude Code — Code | Claude Code — Design | Codex — Code | Codex — Design |
| --- | --- | --- | --- | --- | --- |
| **Manual** *(padrão)* | `accept-edits` + intercept `fs/write_text_file` | `default` + intercept `fs/write_text_file` | `default` + `disallowedTools` + `fs.writeTextFile=false` | `workspace-write` + intercept `fs/write_text_file` | `read-only` + `fs.writeTextFile=false` |
| **Edit** | `accept-edits` | `acceptEdits` | `default` + `disallowedTools` + `fs.writeTextFile=false` | `workspace-write` | `read-only` + `fs.writeTextFile=false` |
| **Smart** | `smart` | `auto` *(se anunciado pela sessão)* | `default` + `disallowedTools` + `fs.writeTextFile=false` | `agent` *(Auto review)* | `read-only` + `fs.writeTextFile=false` |
| **Bypass** *(requer confirmação; volta a Manual ao trocar repo/template/reiniciar)* | `bypass` | `bypassPermissions` | `default` + `disallowedTools` + `fs.writeTextFile=false` | `agent-full-access` | `read-only` + `fs.writeTextFile=false` |

> **Por que Design sempre trava escrita em disco para Claude Code e Codex:** em Design (`Canvas & IR`), o contrato do produto garante que o agente **só edita o Canvas via MCP** e nunca modifica arquivos do repositório. Com `disallowedTools` + `default` no Claude Code e `read-only` no Codex (somados a `fs.writeTextFile: false` e ao bloqueio de `fs/write_text_file` no cliente), o isolamento deixa de depender apenas de obediência ao prompt.

> **Nota sobre `Manual` vs `Edit` no Codex:** no `codex-acp`, o modo nativo `workspace-write` usa `approvals: on-request` com revisor humano (`user`). Na prática, em **Manual** o Figmify também intercepta qualquer `fs/write_text_file` delegado ao cliente ACP, enquanto em **Edit** libera `fs/write_text_file` no escopo do repositório. A descrição na UI deixará isso transparente quando o provedor selecionado for Codex.

#### Negociação pós-`session/new` de Modo e Modelo (ACP v1)
Logo após `session/new` retornar `{ sessionId, configOptions?, modes?, models? }`:
1. **Aplicar modo de permissão resolvido (`target_mode`):**
   - Se `details.mode() != Some(target_mode)`:
     - Verificar se `details.offers_mode(target_mode)`. Se não oferecer (ex.: `auto` no Claude Code para uma conta que não habilita Auto mode), retornar erro claro em português indicando quais modos o agente anunciou e sugerindo outro modo nas configurações.
     - Se existir opção de modo em `configOptions` (`category == "mode"` ou `id == "mode"`), enviar `session/set_config_option` com **`{ "sessionId": sid, "configId": opt_id, "value": target_mode }`** (formato ACP v1 untagged, aceito por `claude-agent-acp`, `codex-acp` e `devin acp`) e aplicar os `configOptions` retornados em `details`.
     - Caso contrário (apenas `modes.availableModes` legado), enviar `session/set_mode` com `{ "sessionId": sid, "modeId": target_mode }`.
2. **Aplicar modelo solicitado (`config.model`):**
   - Para `Devin` local, continua passando `--model` no lançamento (compatibilidade total com o comportamento atual).
   - Para `ClaudeCode`, `Codex` e `Custom`, quando `config.model` estiver preenchido e diferente de `details.model()`:
     - Se houver opção de modelo em `configOptions` (`category == "model"` ou `id == "model"`), chamar `session/set_config_option` com `{ "sessionId": sid, "configId": opt_id, "value": model }` e atualizar `details`.
     - Caso contrário, tentar `session/set_model` com `{ "sessionId": sid, "modelId": model }`.
     - Se o agente recusar o modelo solicitado (`-32602`), retornar erro claro informando que o modelo não está disponível na sessão do provedor.
3. **Troca dinâmica de opções na sessão (`acp_set_config_option`):**
   - Expor comando Tauri `acp_set_config_option(mode, config_id, value)` (bloqueado durante turno ativo via `reserve_turn()`), retornando `{ session: AcpSessionInfo, config: Option<AcpHarnessConfig> }`.
   - Permite trocar modelo, esforço de raciocínio (`effort` / `reasoning_effort` / `thought_level`) ou opções booleanas (`fast`) diretamente no `SessionPanel` sem desconectar nem perder o histórico da sessão ACP.
   - Para opções `type == "boolean"`, envia `{ sessionId, configId, type: "boolean", value: bool }`; para opções `select`, envia `{ sessionId, configId, value: string }` (ACP v1 untagged).
   - **Persistência do modelo:** quando a opção alterada corresponder ao modelo (`category == "model"` ou `id == "model"`), após confirmação do agente, o backend atualiza `workspace.acp_config.model` (exceto no simulador ou em `Devin --cloud`), grava atomicamente em `acp-config-v1.json` (sem `env` nem `Bypass`) e retorna o `config` atualizado no IPC para sincronizar `App.tsx` e `SettingsDialog` — garantindo que um próximo **Novo chat** ou reconexão do **Navegador** mantenha o modelo escolhido. Opções secundárias (`effort`, `reasoning_effort`, `thought_level`, `fast`) permanecem efêmeras na sessão conectada.
   - **Segurança:** recusa alterar `config_id` cujo `category == "mode"` ou `id == "mode"` por esse comando (troca de permissão continua exigindo o fluxo controlado de `SettingsDialog`, com confirmação de `Bypass` e isolamento de Design).

#### Normalização de `PermissionInput`, `Turn::record` e `SessionDetails`
- **`PermissionInput` (`client.rs`):**
  - Expandir `command` tanto quando vier como `String` quanto quando vier como `Array<String>` (ex.: `argv` do Codex, formatado como linha de comando segura), e aceitar `cmd` como fallback se `command` estiver ausente — mantendo a mesma redação de segredos (`contains_secret`, `env_file`, `private_argument`) e o teto de 256 KiB.
  - Reconhecer `evaluate_script` do Chrome DevTools MCP para todos os padrões de nomeação: `title == "evaluate_script"` ou (`title` contém `"evaluate_script"` e contém `"chrome-devtools"` ou `"chrome_devtools"`), cobrindo `Calling evaluate_script from chrome-devtools` (Devin), `mcp__chrome-devtools__evaluate_script` (Claude Code) e `chrome-devtools/evaluate_script` / `chrome_devtools__evaluate_script` (Codex).
- **`Turn::record` (`client.rs`):**
  - Registrar `status` terminal mesmo quando chega diretamente no primeiro evento `tool_call` (sem `tool_call_update` posterior).
  - Considerar `edits_files = true` quando `kind ∈ {"edit", "delete", "move"}` **ou** quando `locations` é um array não vazio em ferramentas cujo `kind` não é `"read"`/`"search"`/`"fetch"`.
  - Manter `agent_thought_chunk` fora de `agent_message_chunk` (não poluir resposta nem parser de blocos de código / `figmify-token-proposal`).
- **`SessionDetails` (`details.rs`):**
  - Adicionar `description: Option<String>` em `Command` (extraído de `availableCommands[i].description`, truncado a 256 caracteres) além de `_meta["cognition.ai/category"]`.
  - Preservar `cognition.ai/supportsImages` e `cognition.ai/activatedPlugins` para o Devin sem quebrar quando ausentes.
  - Reconhecer o tipo de opção (`select` vs `boolean`) em `Setting` para suportar `acp_set_config_option` com segurança.
- **Erros de autenticação (`client.rs`):**
  - Quando a resposta RPC trouxer código `-32000` (ou `authRequired` / mensagem contendo `"auth"` ou `"login"`), incluir a orientação do provedor ativo (`devin auth login`, `claude login` ou `codex login`), nunca expondo tokens nem variáveis de ambiente.

---

### 7.3 Servidor MCP embutido e Chrome DevTools MCP

1. **Negociação de `protocolVersion` (`src-tauri/src/mcp_server/mod.rs`):**
   - Declarar `SUPPORTED_MCP_PROTOCOL_VERSIONS = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"]`.
   - No `initialize`, ler `params["protocolVersion"]`: se estiver na lista suportada, responder exatamente com a versão solicitada; caso contrário, responder com `"2025-11-25"` (mais recente suportada), conforme a seção *Version Negotiation* da spec MCP `2025-11-25`.
   - Incluir `instructions` curtas e agnósticas no `InitializeResult` indicando o escopo (somente leitura em Code / edição do Canvas em Design).
2. **Higiene de `inputSchema` para OpenAI (Codex) e Anthropic (Claude):**
   - Em `src-tauri/src/mcp_server/compose.rs`, remover `"oneOf": [{"required":["nodeType"]}, {"required":["componentName"]}]` de `elements.items` e documentar na `description` do item que cada elemento deve informar `nodeType` (forma/texto) **ou** `componentName` (componente do DS). A validação estrita já é executada por `Layer::parse`.
   - Em `src-tauri/src/mcp_server/mod.rs`, adicionar `"additionalProperties": { "type": "string" }` em `switch_instance_variant.inputSchema.properties.variantProps`.
3. **Labels neutros no histórico de edições do Canvas:**
   - Substituir `"Devin: ..."` em `mcp_server/mod.rs` e `mcp_server/compose.rs` por `"Agente: ..."` (ex.: `"Agente: Criar tela '...'"`, `"Agente: Atualizar nó ..."`).
   - Substituir nome padrão `"DevinScreen.fig"` em `create_document` por `"AgentScreen.fig"`.
4. **Chrome DevTools MCP (`code_browser.rs` e `CodeBrowser.tsx`):**
   - `can_share(config)` checa `!config.use_mock_agent && !is_devin_cloud(config)` (restringindo a checagem de `--cloud` exclusivamente ao provedor `Devin`), garantindo o compartilhamento da aba Chrome em **Devin local**, **Claude Code**, **Codex** e **Personalizado**.

---

### 7.4 Skills, inventário local e proteção de arquivos

1. **Proteção de diretórios do repositório (`src-tauri/src/acp/files.rs`):**
   - Expandir a lista de segmentos bloqueados em `scoped_entry`:
     ```rust
     ".git" | ".ssh" | ".devin" | ".claude" | ".codex" | ".vscode" | ".mcp.json"
     ```
   - Impede leitura ou escrita via callbacks `fs/*` sobre configurações, hooks, permissões e definições de MCP de qualquer um dos três agentes.

2. **Skills aprendidas do Figmify (`src-tauri/src/acp/skills.rs`):**
   - Mantém integralmente o armazenamento em `dev.figmify.app/skills-v1`, o catálogo controlado e a ferramenta MCP `get_project_skills`.
   - Passa a ser alimentado igualmente por Devin CLI, Claude Code e Codex graças à normalização de `Turn::record`.

3. **Inventário local unificado (`src-tauri/src/acp/inventory.rs`):**
   - Evolui `Inventory` para incluir `provider: AgentProvider`, mantendo a projeção estritamente segura (somente `{ name, provider, triggers }` para skills e `{ name, transport, enabled }` para servidores MCP — **nunca** `command`, `args`, `env`, `url`, `headers`, caminhos absolutos ou mensagens de erro brutas):
     - **Devin CLI:** preserva `devin skills list --json` e `devin mcp list --json` (fora de `--cloud`).
     - **Claude Code:** leitura estática e passiva (sem executar código do repositório; ignora symlinks fora da raiz esperada; limite de 1 MiB por arquivo e 512 entradas):
       - *Skills:* extrai `name` do frontmatter YAML (ou nome da pasta) em `<cwd>/.claude/skills/*/SKILL.md` e `<cwd>/.agents/skills/*/SKILL.md` (`provider: "projeto"`), além de `~/.claude/skills/*/SKILL.md` e `~/.agents/skills/*/SKILL.md` (`provider: "usuário"`).
       - *MCPs:* lê apenas nomes e transporte inferido (`type` ou presença de `command` → `"stdio"` / `url` → `"http"`/`"sse"`) de `<cwd>/.mcp.json` e `~/.claude.json` (seção global `mcpServers` + entrada `projects[cwd].mcpServers`), cruzando `disabledMcpjsonServers` / `enabledMcpjsonServers` de `<cwd>/.claude/settings.json` e `.claude/settings.local.json`.
     - **Codex:** leitura estática e passiva:
       - *Skills:* `<cwd>/.agents/skills/*/SKILL.md` e `<cwd>/.codex/skills/*/SKILL.md` (`provider: "projeto"`), mais `~/.agents/skills/*/SKILL.md` e `$CODEX_HOME/skills/*/SKILL.md` (padrão `~/.codex/skills`, `provider: "usuário"`).
       - *MCPs:* lê `<cwd>/.codex/config.toml` e `$CODEX_HOME/config.toml` (padrão `~/.codex/config.toml`), extraindo apenas o nome de cada tabela `[mcp_servers.<nome>]`, transporte (`stdio` se declarar `command`, `http` se declarar `url`) e `enabled` (`false` se `enabled = false`, `true` caso contrário).

---

### 7.5 Interface do usuário (UX)

#### `SettingsDialog.tsx`
- **Seletor de provedor** no topo do formulário (botões de rádio/segmentos): **Devin CLI**, **Claude Code**, **Codex** e **Personalizado** (desabilitados apenas quando **Usar simulador local** estiver marcado).
- **Cartão de status do provedor selecionado:**
  - Mostra detecção em tempo real: adaptador encontrado no `PATH`, CLI auxiliar encontrado (`claude`/`codex`), ou modo fallback `npx` com pacote e versão fixados.
  - Quando o provedor selecionado depender do fallback `npx` e esse pacote ainda não estiver aprovado em `acp-adapter-trust-v1.json`, exibe um bloco claro com o comando exato (`npx -y @agentclientprotocol/...`) e checkbox de confirmação única antes de liberar **Salvar configuração**.
- **Modo de permissão do agente:**
  - Título neutro (`Modo de permissão`) e disponível para **Devin CLI** (local, fora de `--cloud`/`--sandbox`), **Claude Code** e **Codex**.
  - Descrições adaptadas ao agente selecionado, explicando o isolamento automático de **Canvas & IR (Design)** e preservando a confirmação obrigatória + aviso de retorno a Manual para **Bypass**.
- **Autenticação opcional:**
  - Campo de chave contextualizado ao provedor (`WINDSURF_API_KEY`, `ANTHROPIC_API_KEY`, `CODEX_API_KEY`), informando que deixá-lo vazio usa a sessão autenticada da CLI (`devin auth login`, `claude login`, `codex login`).
  - Ao trocar de provedor no diálogo, o campo lê/edita apenas a chave do provedor selecionado sem exibir nem copiar segredos de outros provedores.
- **Seção avançada / personalizada:**
  - `Executável ACP` e `Argumentos` permanecem acessíveis para customização (recolhíveis ou claros nos presets, sempre abertos em **Personalizado**); `Tipo de agente (--agent-type)` aparece apenas quando o provedor é **Devin CLI**.

#### `SessionPanel.tsx` e demais telas
- `SessionPanel.tsx`:
  - Título da seção local dinâmico: `Devin CLI local`, `Claude Code local` ou `Codex local`.
  - Exibe `description` nos comandos anunciados (`available_commands_update`) e reconhece skills tanto por `category === "skills"` quanto por prefixo `$` (Codex).
  - Controles inline (select/toggle) para chamar `acp_set_config_option` nas opções anunciadas pelo agente (`model`, `effort`/`reasoning_effort`/`thought_level`, `fast`), exceto `mode` (que continua gerenciado pelas Configurações); ao trocar o modelo, sincroniza `workspace.acpConfig.model` no `App.tsx` e persiste em `acp-config-v1.json`, mantendo as demais opções efêmeras na sessão atual.
- Textos neutros em `AgentPanel.tsx` (nome real do provedor no cabeçalho e empty states), `TokensView.tsx`, `FastRefresh.tsx`, `CanvasViewport.tsx`, `DesignSystemsDialog.tsx`, `mock_agent.rs` e `mock_preview.rs`.

#### Harness de engenharia do próprio repositório **(proposta)**
- Adicionar `CLAUDE.md` enxuto na raiz do repositório referenciando `@AGENTS.md`, permitindo que contribuidores usando Claude Code no desenvolvimento do próprio Figmify herdem automaticamente as instruções de `AGENTS.md` e das skills em `.agents/skills/`, sem duplicar texto e mantendo `pnpm check:harness` íntegro.

---

## 8. O que fica a critério da implementação

- Divisão interna de arquivos auxiliares em `src-tauri/src/acp/` (ex.: `providers.rs`, `config_store.rs`, `adapter_trust.rs`, submódulos de `inventory.rs`).
- Estratégia de parsing de `[mcp_servers.*]` no `config.toml` do Codex: parser mínimo dedicado em Rust (preferível para não adicionar dependências externas ao `Cargo.lock` sob `--locked`) ou uso de crate leve se já estiver no grafo de dependências.
- Organização visual exata (espaçamento, classes Tailwind/CSS) dos cartões de provedor e do bloco de opções avançadas em `SettingsDialog.tsx`, seguindo o sistema visual atual do Figmify.
- Estrutura detalhada das fixtures `stdio` em `src-tauri/src/acp/tests.rs` e dos casos Playwright em `tests/studio/`, desde que cubram os critérios de aceite abaixo.

---

## 9. Critérios de aceite e validação

1. **Testes Rust (`pnpm test:rust` e `--ignored`):**
   - Fixtures `stdio` ponta a ponta cobrindo os 3 protocolos: **Devin**, **Claude Code** (modos `default`/`acceptEdits`/`bypassPermissions`, `_meta.claudeCode.options` com `disallowedTools` em Design, `session/set_config_option` de modelo, `mcp__chrome-devtools__evaluate_script`, `available_commands_update` com `description`) e **Codex** (modos `read-only`/`workspace-write`/`agent`/`agent-full-access`, `_meta.mcpStartupAwaitTimeoutMs`, `session/set_config_option` de modo/modelo, `command` em array/`cmd`, `skills` `$`).
   - Testes de `files.rs` rejeitando `.claude/...` e `.codex/...`.
   - Testes de `inventory.rs` para Devin, Claude Code (`.claude/skills`, `.agents/skills`, `.mcp.json`, `~/.claude.json`, `.claude/settings.json`) e Codex (`.agents/skills`, `.codex/skills`, `.codex/config.toml`), provando ausência de segredos/caminhos/args/URLs no JSON serializado.
   - Testes de `mcp_server` validando negociação de `protocolVersion` (`2025-11-25`, `2025-06-18`, `2024-11-05` e fallback) e ausência de `oneOf` em todos os `inputSchema`.
   - Testes de persistência (`acp-config-v1.json`) e aprovação `npx` (`acp-adapter-trust-v1.json`) garantindo gravação atômica, exclusão de `env` e rebaixamento de `Bypass` para `Manual`.
2. **Testes Node (`pnpm test`):** cobertura de `src/agent/providers.ts` e `src/agent/session.ts` para os 3 provedores, retrocompatibilidade da migração `--permission-mode` do Devin e exclusão de credenciais em `launchOptions`.
3. **Testes Playwright Studio (`pnpm test:studio`):** troca de provedor em `SettingsDialog`, confirmação de fallback `npx`, modos de permissão e `Bypass` por provedor, troca somente de permissão preservando navegador/histórico, troca de opção de sessão no `SessionPanel` e exibição neutra do nome do agente.
4. **Integridade e documentação:** `pnpm check:harness` e `pnpm test:ci` 100% verdes; documentação atualizada em `docs/code-e-agente.md`, `docs/product-decisions.md`, `README.md` e nos `AGENTS.md` afetados.
