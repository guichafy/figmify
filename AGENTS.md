# AGENTS.md

Instruções raiz para agentes de código que trabalham no repositório **Figmify**.

## Visão geral

**Figmify** é um aplicativo desktop (Tauri v2) que cria e roda projetos web React, lê e grava arquivos `.fig` localmente (sem API do Figma), oferece edição visual em Canvas, associa camadas a componentes de Design System e gera código com agentes via ACP (**Devin CLI**, **Claude Code**, **Codex** e **Personalizado**). Backend em Rust; frontend em React 19, TypeScript, Vite e Tailwind CSS v4.

- [README.md](README.md) — visão geral do produto e comandos essenciais.
- [docs/guia-de-uso.md](docs/guia-de-uso.md), [docs/code-e-agente.md](docs/code-e-agente.md) e [docs/testes-e-qualidade.md](docs/testes-e-qualidade.md) — comportamento detalhado, limites operacionais e guias de teste. Consulte a área afetada antes de mudar seu comportamento e atualize a documentação correspondente na mesma mudança.
- [docs/product-decisions.md](docs/product-decisions.md) — decisões permanentes de produto que devem ser preservadas.
- [docs/README.md](docs/README.md) — índice completo da documentação, análises técnicas, especificações e arquivo histórico.

## Preparar o ambiente

Requer Node.js 24, pnpm e Rust estável (versões do CI em [.github/workflows/tests.yml](.github/workflows/tests.yml)).

```bash
pnpm install --frozen-lockfile
pnpm exec playwright install --only-shell chromium
```

Instale as dependências antes de compilar o Rust: `src-tauri/build.rs` copia recursos de `node_modules/chrome-devtools-mcp`. Use `pnpm tauri:dev` para abrir o app completo (`pnpm dev` serve apenas o frontend na porta fixa `1420`).

## Mapa de módulos e `AGENTS.md` locais

Leia o `AGENTS.md` do diretório antes de alterar arquivos daquele domínio.

### Backend (`src-tauri/`)

| Módulo | Responsabilidade | Guia local |
| --- | --- | --- |
| `src-tauri/` | Estado gerenciado, comandos Tauri, `error.rs`, `fs_atomic.rs` | [src-tauri/AGENTS.md](src-tauri/AGENTS.md) |
| `src-tauri/src/figma/` | Formato Kiwi, parser, round-trip `.fig`, protótipos, IR, tokens | [figma/AGENTS.md](src-tauri/src/figma/AGENTS.md) |
| `src-tauri/src/editor/` | Grafo de cena, `EditorOp`, histórico, Auto Layout (`taffy`), modos | [editor/AGENTS.md](src-tauri/src/editor/AGENTS.md) |
| `src-tauri/src/acp/` | Cliente ACP multi-provedor, `providers.rs`, `config_store.rs`, `files.rs`, turnos, `skills.rs`, simulador | [acp/AGENTS.md](src-tauri/src/acp/AGENTS.md) |
| `src-tauri/src/mcp_server/` | Servidor MCP embutido (`2025-11-25`..`2024-11-05`) e ponte loopback com o Canvas | [mcp_server/AGENTS.md](src-tauri/src/mcp_server/AGENTS.md) |
| `src-tauri/src/browser/` | Chrome isolado, CDP, `code_browser`, `visual_review`, `visual_diff` | [browser/AGENTS.md](src-tauri/src/browser/AGENTS.md) |
| `src-tauri/src/dev_server/` | Detecção estática e ciclo de vida do servidor local em Code | [dev_server/AGENTS.md](src-tauri/src/dev_server/AGENTS.md) |
| `src-tauri/src/fast_refresh/` | Análise AST e configuração do plugin Vite React | [fast_refresh/AGENTS.md](src-tauri/src/fast_refresh/AGENTS.md) |
| `src-tauri/src/workspace/` | Projetos, app dos projetos criados (`web_app/`), templates (`template_studio.rs`), `repository_files.rs` | [workspace/AGENTS.md](src-tauri/src/workspace/AGENTS.md) |
| `src-tauri/src/design_systems/` | Perfis multi-DS em 3 camadas, CLI do shadcn, skills e MCPs por DS | [design_systems/AGENTS.md](src-tauri/src/design_systems/AGENTS.md) |
| `src-tauri/src/code_connect/` | Vínculos locais (`figmify.connect.json`) e descoberta | [code_connect/AGENTS.md](src-tauri/src/code_connect/AGENTS.md) |
| `src-tauri/src/storybook/` | Catálogo de componentes e prévia Vite | [storybook/AGENTS.md](src-tauri/src/storybook/AGENTS.md) |

### Frontend (`src/`) e Testes (`tests/`)

| Módulo | Responsabilidade | Guia local |
| --- | --- | --- |
| `src/` | Regras globais de UI, `App.tsx`, `src/shell/`, `src/lib/`, `src/types/` | [src/AGENTS.md](src/AGENTS.md) |
| `src/agent/` | Chat, `AgentPanel`, `providers.ts`, sessões, permissões, navegador e prévias de Code | [src/agent/AGENTS.md](src/agent/AGENTS.md) |
| `src/canvas/` | Motores DOM/SVG e Skia/CanvasKit, exportação, guias e índice espacial | [src/canvas/AGENTS.md](src/canvas/AGENTS.md) |
| `src/editor/` | `CanvasViewport`, inspetor, árvore de camadas, propriedades e imagens | [src/editor/AGENTS.md](src/editor/AGENTS.md) |
| `src/prototype/` | Painel e reprodutor de protótipos navegáveis e entrada de gestos | [src/prototype/AGENTS.md](src/prototype/AGENTS.md) |
| `src/design-system/` | Code Connect visual, perfis DS, componentes e tokens | [src/design-system/AGENTS.md](src/design-system/AGENTS.md) |
| `src/projects/` | Tela inicial de projetos e construtor de templates pessoais | [src/projects/AGENTS.md](src/projects/AGENTS.md) |
| `tests/` | Suítes Node, Playwright Studio e casos Semgrep | [tests/AGENTS.md](tests/AGENTS.md) |

## Skills de engenharia (`.agents/skills/`)

Ative a skill correspondente ao iniciar um desses fluxos:

- [`tauri-ipc-command`](.agents/skills/tauri-ipc-command/SKILL.md) — criar ou alterar comandos Tauri ponta a ponta (Rust → `tauri.ts` → tipos → mock Playwright → permissões).
- [`figma-roundtrip-change`](.agents/skills/figma-roundtrip-change/SKILL.md) — alterar parser, Kiwi, round-trip, clipboard, instâncias aninhadas ou protótipos `.fig`.
- [`editor-op-change`](.agents/skills/editor-op-change/SKILL.md) — criar ou alterar `EditorOp`, histórico, propagação entre arquivos, Auto Layout ou composição MCP.
- [`browser-visual-review`](.agents/skills/browser-visual-review/SKILL.md) — alterar Chrome/CDP, `code_browser`, `visual_review`, `visual_diff` ou `fast_refresh`.
- [`studio-e2e-test`](.agents/skills/studio-e2e-test/SKILL.md) — criar ou atualizar testes Playwright em `tests/studio/` e o contrato de mock IPC em `tests/studio/tauri.mjs`.

## Validar uma mudança

Rode o que corresponde à área alterada e, antes de concluir uma mudança ampla, `pnpm test:ci`.

| Área alterada | Comando |
| --- | --- |
| Integridade de `AGENTS.md`, skills e paridade IPC | `pnpm check:harness` |
| Tipos e build do frontend | `pnpm build` |
| Lógica TypeScript em `src/lib` e `src/agent` | `pnpm test` |
| Interface, navegação ou contrato IPC | `pnpm test:studio` |
| Rust | `pnpm test:rust` |
| Leitura, gravação ou clipboard do `.fig` | `pnpm test:figma` |
| ACP ou ponte MCP | `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored` |
| Catálogo e descoberta de componentes | `pnpm test:studio` e `pnpm test:rust` |
| Navegador, CDP ou comparação visual | `pnpm test:browser` (requer Google Chrome) |
| Fast Refresh | `pnpm test:fast-refresh` (requer npm, pnpm e internet) |
| App dos projetos criados (`src-tauri/templates/web/`, `web_app/`) ou CSS exportado em Tokens | `pnpm test:template` (requer npm e internet) |
| Regras do Semgrep em `.semgrep/` | `pnpm test:semgrep` e `pnpm lint:semgrep` (requer `uv`) |

`pnpm test:ci` **não** inclui `test:browser`, `test:fast-refresh`, `test:template` nem `test:compat`. Rode os três primeiros à parte ao mexer nessas áreas; `test:compat` usa arquivos locais e só deve rodar quando pedido.

Para rodar um único teste:

```bash
node --experimental-strip-types --test --test-name-pattern="parte do nome" tests/agent.test.mjs
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib nome_do_teste
pnpm exec playwright test --config tests/studio/playwright.config.mjs -g "parte do nome"
```

O último usa o conteúdo de `dist/`: rode `pnpm build` antes.

## Convenções e restrições globais

- **Idioma:** textos da interface e documentação em português do Brasil, com acentuação correta. Identificadores, comentários de código e nomes de testes em inglês. Comentários explicam o motivo ou uma restrição, nunca o óbvio.
- **Estilo:** não há ESLint nem Prettier; siga o estilo do arquivo. Não rode `cargo fmt` no projeto todo (mantenha formatação apenas no que você alterou).
- **Invariantes inegociáveis:**
  - **Figma offline:** zero chamadas à API do Figma ou token.
  - **Canvas e Code separados:** sessões ACP, histórico e permissões isolados; ponte MCP só edita o Canvas durante pedido de design.
  - **Arquivos do repositório:** todo caminho relativo ao repositório passa por `src-tauri/src/acp/files.rs` (sem travessia nem symlinks).
  - **Dados sensíveis:** nunca exponha credenciais, variáveis de ambiente ou argumentos de servidores na interface, nos logs ou nos testes.
- **Não altere sem pedido explícito:**
  - Identificadores do Figmify (`dev.figmify.app`, `.figmify/`, `figmify.connect.json`, chaves `figmify.*`, metadados `figmify` no `.fig`).
  - Referências de teste em `src-tauri/tests/fixtures/` e `tests/storybook/snapshots/` (nunca regenere para fazer um teste passar).
  - Arquivos gerados ou locais: `dist/`, `storybook-static/`, `test-results/`, `src-tauri/target/`, `src-tauri/gen/` e `.worktrees/`.

## Git

- Confira `git status` antes de começar e preserve mudanças que não são suas.
- Faça commit ou push somente quando for pedido.
- Mensagens em inglês no formato Conventional Commits (`fix(figma): ...`, `feat(projects): ...`).
- Não versione arquivos `.fig` privados, credenciais ou saídas de `.figmify/`.

### Fluxo trunk-based

A `main` é o único tronco de integração. A [regra de proteção](https://github.com/guichafy/figmify/settings/rules/30535555) exige histórico linear e pull request (PR), sem exceções. Push direto, force push e exclusão da `main` estão bloqueados.

1. **Crie uma branch curta por mudança.** Com a árvore de trabalho limpa, execute `git fetch origin` e `git switch --no-track -c fix/figma-clipboard origin/main`. Adapte o nome ao escopo da tarefa. Se já estiver na branch da tarefa, continue nela.
2. **Abra um PR pequeno para a `main`.** Rode as validações da área e, quando solicitado, publique a branch com `git push -u origin HEAD`. Descreva no PR a mudança, os testes executados e as pendências. Use rascunho enquanto o trabalho estiver incompleto.
3. **Mantenha a branch atualizada.** Se a `main` avançar, execute `git fetch origin` e `git rebase origin/main` na branch da tarefa. Resolva conflitos e repita as validações. Se o rebase reescrever commits já publicados, confira se há trabalho remoto de terceiros antes de republicar. Use `git push --force-with-lease` somente na sua branch e com autorização para reescrever o histórico.
4. **Confira os requisitos de merge.** A branch deve estar atualizada com a `main`, todas as conversas devem estar resolvidas e os três checks do GitHub Actions devem passar na versão atual do PR (`checks`, `template` e `semgrep`). A regra geral exige zero aprovações humanas.
5. **Integre com Rebase and merge.** É o único método habilitado no repositório. Merge commits e squash estão desativados. Quando a integração estiver autorizada e o PR estiver pronto, ative o **auto-merge** no próprio PR se ainda houver checks em andamento. O GitHub concluirá o rebase quando os requisitos forem atendidos. Se todos já estiverem satisfeitos, use **Rebase and merge** diretamente.
6. **Confirme a conclusão.** Verifique se o PR aparece como `Merged`. O GitHub exclui automaticamente a branch remota de origem após o merge. Para a próxima mudança, crie outra branch a partir de `origin/main` atualizado.
