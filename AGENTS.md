# AGENTS.md

Instruções raiz para agentes de código que trabalham no repositório **Figmify**.

## Visão geral

**Figmify** é um aplicativo desktop (Tauri v2) que cria e roda projetos web React (shadcn/ui em Radix UI e Base UI), lê e grava arquivos `.fig` localmente (sem API do Figma), oferece edição visual em Canvas, associa camadas a componentes de Design System e gera código com agentes via ACP (**Devin CLI**, **Claude Code**, **Codex** e **Personalizado**). Backend em Rust; frontend em React 19, TypeScript, Vite e Tailwind CSS v4.

- [README.md](README.md), [docs/guia-de-uso.md](docs/guia-de-uso.md), [docs/code-e-agente.md](docs/code-e-agente.md), [docs/testes-e-qualidade.md](docs/testes-e-qualidade.md), [docs/product-decisions.md](docs/product-decisions.md) e [docs/README.md](docs/README.md). Consulte a área afetada antes de mudar comportamento e atualize a doc na mesma mudança.

## Preparar o ambiente

Requer Node.js 24, pnpm e Rust estável (versões do CI em [.github/workflows/tests.yml](.github/workflows/tests.yml)).

```bash
pnpm install --frozen-lockfile
pnpm exec playwright install --only-shell chromium
```

Instale dependências antes de compilar o Rust: `src-tauri/build.rs` copia recursos de `node_modules/chrome-devtools-mcp`. Use `pnpm tauri:dev` para abrir o app completo (`pnpm dev` serve apenas o frontend na porta `1420`).

## Mapa de módulos (`AGENTS.md` locais)

Leia o `AGENTS.md` do diretório antes de alterar arquivos daquele domínio.

### Backend (`src-tauri/`)

| Módulo (`AGENTS.md`) | Responsabilidade |
| --- | --- |
| [`src-tauri/`](src-tauri/AGENTS.md) | Estado gerenciado, comandos Tauri, `error.rs`, `fs_atomic.rs` |
| [`src-tauri/src/figma/`](src-tauri/src/figma/AGENTS.md) | Kiwi, parser, round-trip `.fig`, `shadcn_kit`, protótipos, IR, tokens |
| [`src-tauri/src/editor/`](src-tauri/src/editor/AGENTS.md) | Grafo de cena, `EditorOp`, histórico, Auto Layout (`taffy`), modos |
| [`src-tauri/src/acp/`](src-tauri/src/acp/AGENTS.md) | Cliente ACP multi-provedor, `providers.rs`, `config_store.rs`, `files.rs`, turnos, `skills.rs` |
| [`src-tauri/src/mcp_server/`](src-tauri/src/mcp_server/AGENTS.md) | Servidor MCP embutido (`2025-11-25`..`2024-11-05`) e ponte loopback |
| [`src-tauri/src/browser/`](src-tauri/src/browser/AGENTS.md) | Chrome isolado, CDP, `code_browser`, `inspect`, `visual_review`, `visual_diff` |
| [`src-tauri/src/dev_server/`](src-tauri/src/dev_server/AGENTS.md) | Detecção estática, instalação, aprovações e ciclo de vida do servidor local |
| [`src-tauri/src/fast_refresh/`](src-tauri/src/fast_refresh/AGENTS.md) | Análise AST e configuração do plugin Vite React |
| [`src-tauri/src/workspace/`](src-tauri/src/workspace/AGENTS.md) | Projetos, apps gerados (`web_app/`), templates (`template_studio.rs`), `repository_files.rs` |
| [`src-tauri/src/design_systems/`](src-tauri/src/design_systems/AGENTS.md) | Perfis 3 camadas (shadcn Radix/Base UI), CLI/registries shadcn, skills e MCPs |
| [`src-tauri/src/code_connect/`](src-tauri/src/code_connect/AGENTS.md) | Vínculos locais (`figmify.connect.json`), descoberta e ajustes TSX |
| [`src-tauri/src/storybook/`](src-tauri/src/storybook/AGENTS.md) | Catálogo de componentes e prévia Vite com inspetor React |

### Frontend (`src/`) e Testes (`tests/`)

| Módulo (`AGENTS.md`) | Responsabilidade |
| --- | --- |
| [`src/`](src/AGENTS.md) | Regras globais de UI, `App.tsx`, `src/shell/`, `src/lib/`, `src/types/` |
| [`src/agent/`](src/agent/AGENTS.md) | Chat, `AgentPanel`, `ContextPicker`, `CodeSidebar`, sessões, permissões, navegador e prévias |
| [`src/canvas/`](src/canvas/AGENTS.md) | Motores DOM/SVG e Skia/CanvasKit, exportação, guias e índice espacial |
| [`src/editor/`](src/editor/AGENTS.md) | `CanvasViewport`, inspetor, árvore de camadas, propriedades e imagens |
| [`src/prototype/`](src/prototype/AGENTS.md) | Painel e reprodutor de protótipos navegáveis e entrada de gestos |
| [`src/design-system/`](src/design-system/AGENTS.md) | Code Connect, perfis DS, registries shadcn, componentes e tokens |
| [`src/projects/`](src/projects/AGENTS.md) | Tela inicial de projetos e construtor de templates pessoais |
| [`tests/`](tests/AGENTS.md) | Suítes Node, Playwright Studio e casos Semgrep |

## Skills (`.agents/skills/` ↔ `.claude/skills/`)

Ative a skill correspondente ao fluxo:

- [`tauri-ipc-command`](.agents/skills/tauri-ipc-command/SKILL.md) — comandos Tauri IPC (Rust → `tauri.ts` → tipos → mock → permissões).
- [`figma-roundtrip-change`](.agents/skills/figma-roundtrip-change/SKILL.md) — parser, Kiwi, round-trip, clipboard, instâncias e protótipos `.fig`.
- [`editor-op-change`](.agents/skills/editor-op-change/SKILL.md) — `EditorOp`, histórico, propagação, Auto Layout, props nativas e modos.
- [`browser-visual-review`](.agents/skills/browser-visual-review/SKILL.md) — Chrome/CDP, `code_browser`, `inspect`, `visual_review`, `visual_diff` e `fast_refresh`.
- [`dev-server-and-run-project`](.agents/skills/dev-server-and-run-project/SKILL.md) — `dev_server`, instalação, aprovações, conflitos Vite e **Rodar projeto**.
- [`mcp-server-and-acp-change`](.agents/skills/mcp-server-and-acp-change/SKILL.md) — ferramentas MCP embutidas, provedores/permissões ACP e dogfooding MCP.
- [`design-system-and-shadcn-toolkit`](.agents/skills/design-system-and-shadcn-toolkit/SKILL.md) — perfis DS, CLI/registries shadcn, `shadcn_kit`, Code Connect e `toolkit.rs`.
- [`web-app-template-change`](.agents/skills/web-app-template-change/SKILL.md) — modelos `templates/web/` (Radix/Base UI), `web_app/` e `test-web-app.mjs`.
- [`shadcn-mcp-templates`](.agents/skills/shadcn-mcp-templates/SKILL.md) — usar o MCP `shadcn` para templates/registries (nunca na raiz do estúdio).
- [`studio-e2e-test`](.agents/skills/studio-e2e-test/SKILL.md) — testes Playwright em `tests/studio/` e mock IPC em `tests/studio/tauri.mjs`.
- [`studio-ui-visual-qa`](.agents/skills/studio-ui-visual-qa/SKILL.md) — inspeção visual no navegador (`1100×700`/`1440×900`, claro/escuro, CSP) quando pedida.

## Validar uma mudança

Rode o que corresponde à área alterada e, em mudanças amplas, `pnpm test:ci`:

| Área alterada | Comando |
| --- | --- |
| `AGENTS.md`, skills, hooks ou paridade IPC/MCP | `pnpm check:harness` |
| Tipos e build do frontend | `pnpm build` |
| Lógica TS em `src/lib` e `src/agent` | `pnpm test` |
| Interface, navegação ou contrato IPC | `pnpm test:studio` |
| Rust / `.fig` | `pnpm test:rust` / `pnpm test:figma` |
| ACP, ponte MCP ou Vite externo | `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored` |
| Navegador/CDP ou Fast Refresh | `pnpm test:browser` / `pnpm test:fast-refresh` |
| Apps gerados (`templates/web/`, `web_app/`) | `pnpm test:template` (requer npm e internet) |
| Regras do Semgrep em `.semgrep/` | `pnpm test:semgrep` e `pnpm lint:semgrep` (requer `uv`) |

`pnpm test:ci` **não** inclui `test:browser`, `test:fast-refresh`, `test:template` nem `test:compat` (só quando pedido). Para um teste isolado:

```bash
node --experimental-strip-types --test --test-name-pattern="parte do nome" tests/agent.test.mjs
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib nome_do_teste
pnpm build && pnpm exec playwright test --config tests/studio/playwright.config.mjs -g "parte do nome"
```

## Convenções e restrições globais

- **Idioma:** UI e documentação em português do Brasil com acentuação correta. Identificadores, comentários e nomes de testes em inglês. Comentários explicam o motivo ou restrição, nunca o óbvio.
- **Estilo:** sem ESLint/Prettier; siga o estilo do arquivo. Não rode `cargo fmt` no projeto todo (formate apenas o que alterou).
- **Invariantes inegociáveis:**
  - **Figma offline:** zero chamadas à API do Figma ou token.
  - **Canvas e Code separados:** sessões ACP, histórico e permissões isolados; ponte MCP só edita o Canvas durante pedido de design.
  - **Arquivos do repositório:** todo caminho relativo passa por `src-tauri/src/acp/files.rs` (sem travessia nem symlinks).
  - **Dados sensíveis:** nunca exponha credenciais, variáveis de ambiente, URLs privadas ou argumentos de servidores na UI, logs ou testes.
- **Não altere sem pedido explícito:**
  - Identificadores do Figmify (`dev.figmify.app`, `.figmify/`, `figmify.connect.json`, chaves `figmify.*`, metadados `figmify` no `.fig`).
  - Referências de teste em `src-tauri/tests/fixtures/` (nunca regenere para fazer um teste passar).
  - Arquivos gerados ou locais: `dist/`, `storybook-static/`, `test-results/`, `src-tauri/target/`, `src-tauri/gen/` e `.worktrees/`.

## Git

- Confira `git status` antes de começar e preserve mudanças que não são suas.
- Faça commit ou push somente quando for pedido. Mensagens em inglês no padrão Conventional Commits (`fix(figma): ...`).
- Não versione arquivos `.fig` privados, credenciais ou saídas de `.figmify/`.

### Fluxo trunk-based

A `main` é o único tronco de integração. A [regra de proteção](https://github.com/guichafy/figmify/settings/rules/30535555) exige histórico linear e pull request (PR), sem exceções. Push direto, force push e exclusão da `main` estão bloqueados.

1. **Crie uma branch curta por mudança.** Com a árvore de trabalho limpa, execute `git fetch origin` e `git switch --no-track -c fix/figma-clipboard origin/main`. Adapte o nome ao escopo da tarefa. Se já estiver na branch da tarefa, continue nela.
2. **Abra um PR pequeno para a `main`.** Rode as validações da área e, quando solicitado, publique a branch com `git push -u origin HEAD`. Descreva no PR a mudança, os testes executados e as pendências. Use rascunho enquanto o trabalho estiver incompleto.
3. **Mantenha a branch atualizada.** Se a `main` avançar, execute `git fetch origin` e `git rebase origin/main` na branch da tarefa. Resolva conflitos e repita as validações. Se o rebase reescrever commits já publicados, confira se há trabalho remoto de terceiros antes de republicar. Use `git push --force-with-lease` somente na sua branch e com autorização para reescrever o histórico.
4. **Confira os requisitos de merge.** A branch deve estar atualizada com a `main`, todas as conversas devem estar resolvidas e os três checks do GitHub Actions devem passar na versão atual do PR (`checks`, `template` e `semgrep`). A regra geral exige zero aprovações humanas.
5. **Integre com Rebase and merge.** É o único método habilitado no repositório. Merge commits e squash estão desativados. Quando a integração estiver autorizada e o PR estiver pronto, ative o **auto-merge** no próprio PR se ainda houver checks em andamento. O GitHub concluirá o rebase quando os requisitos forem atendidos. Se todos já estiverem satisfeitos, use **Rebase and merge** diretamente.
6. **Confirme a conclusão.** Verifique se o PR aparece como `Merged`. O GitHub exclui automaticamente a branch remota de origem após o merge. Para a próxima mudança, crie outra branch a partir de `origin/main` atualizado.
