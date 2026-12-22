# AGENTS.md

Instruções para agentes de código que trabalham neste repositório.

## O projeto

**Figmify** é um aplicativo desktop (Tauri v2) que lê arquivos `.fig` localmente, permite editar o design em um Canvas, associa camadas aos componentes de um Design System e gera código com um agente via ACP (por padrão, o Devin CLI). O backend é Rust. O frontend usa React 19, TypeScript, Vite e Tailwind CSS v4.

- [README.md](README.md) descreve o comportamento do produto, os limites e os testes em detalhe. Consulte a seção da área antes de mudar o comportamento dela.
- [HANDOFF.md](HANDOFF.md) registra decisões de produto que devem ser preservadas. É um retrato datado: confira o estado atual no código e no Git.

## Preparar o ambiente

Requer Node.js 24, pnpm e Rust estável (as versões do CI estão em [tests.yml](.github/workflows/tests.yml)).

```bash
pnpm install --frozen-lockfile
pnpm exec playwright install --only-shell chromium
```

Instale as dependências antes de compilar o Rust: o build do Tauri copia recursos de `node_modules/chrome-devtools-mcp`.

Use `pnpm tauri:dev` para abrir o aplicativo. `pnpm dev` serve apenas o frontend na porta fixa 1420, sem o backend.

## Validar uma mudança

Rode o que corresponde à área alterada e, antes de concluir uma mudança ampla, `pnpm test:ci`.

| Área alterada | Comando |
| --- | --- |
| Tipos e build do frontend | `pnpm build` |
| Lógica TypeScript em `src/lib` e `src/agent` | `pnpm test` |
| Interface, navegação ou contrato IPC | `pnpm test:studio` |
| Rust | `pnpm test:rust` |
| Leitura, gravação ou clipboard do `.fig` | `pnpm test:figma` |
| ACP ou ponte MCP | `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored` |
| Storybook ou descoberta de componentes | `pnpm test:storybook` |
| Navegador, CDP ou comparação visual | `pnpm test:browser` (requer Google Chrome) |
| Fast Refresh | `pnpm test:fast-refresh` (requer npm, pnpm e internet) |
| Regras do Semgrep em `.semgrep/` | `pnpm test:semgrep` e `pnpm lint:semgrep` (requer uv) |

`pnpm test:ci` **não** inclui `test:browser`, `test:fast-refresh` nem `test:compat`. Rode os dois primeiros à parte ao mexer nessas áreas. `test:compat` depende de arquivos locais e de um Storybook externo; use só quando for pedido.

Para rodar um único teste:

```bash
node --experimental-strip-types --test --test-name-pattern="parte do nome" tests/agent.test.mjs
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib nome_do_teste
pnpm exec playwright test --config tests/studio/playwright.config.mjs -g "parte do nome"
```

O último usa o conteúdo de `dist/`: rode `pnpm build` antes.

## Mapa do código

| Caminho | Responsabilidade |
| --- | --- |
| `src/App.tsx` | Estado principal e composição das áreas |
| `src/agent/` | Chat, sessões, permissões, navegador e prévias de Code |
| `src/canvas/` | Renderizadores DOM/SVG e Skia, exportação e índice espacial |
| `src/components/` | Painéis, diálogos e telas |
| `src/lib/` | Funções auxiliares e a camada IPC (`tauri.ts`) |
| `src/types/index.ts` | Tipos compartilhados, em geral espelho dos serializados pelo Rust. Alguns ficam no módulo da área, como `src/agent/browser.ts` |
| `src-tauri/src/lib.rs` | Estado gerenciado e registro dos comandos Tauri |
| `src-tauri/src/figma/` | Formato Kiwi, parser, gravação do `.fig`, IR e tokens |
| `src-tauri/src/editor/` | Grafo de cena, transações, Auto Layout e variantes |
| `src-tauri/src/acp/` | Cliente ACP, simulador e acesso a arquivos do repositório |
| `src-tauri/src/mcp_server/` | Servidor MCP e ponte local com o Canvas |
| `src-tauri/src/browser.rs`, `code_browser.rs` | Chrome isolado, CDP e aba compartilhada |
| `src-tauri/src/visual_review.rs`, `visual_diff.rs` | Referência do Canvas e medição de diferenças |
| `src-tauri/src/design_systems/`, `code_connect/`, `storybook/` | Perfis, vínculos e catálogo de componentes |
| `src-tauri/src/workspace/` | Documentos abertos, projetos e templates |

Muitos módulos Rust começam com um comentário `//!` que explica suas restrições. Leia antes de editar e atualize se a restrição mudar.

## Convenções

- Textos da interface e documentação em português do Brasil, com acentuação correta. Identificadores, comentários de código e nomes de testes em inglês.
- Comentários explicam o motivo ou uma restrição, não o que a linha faz.
- No frontend, chame `invoke` e `listen` somente em `src/lib/tauri.ts`.
- No Rust, comandos que podem falhar retornam `AppResult<T>` com um `AppError` de `src-tauri/src/error.rs`. A mensagem chega à interface como texto.
- `pnpm test` importa os arquivos `.ts` diretamente no Node. Nos módulos testados, use `import type` para tipos, inclua a extensão `.ts` nos imports de valores e evite `enum`, `namespace` e JSX.
- As cores da interface vêm das variáveis em `src/index.css`, com versões clara e escura. As cores do documento Figma são independentes do tema.
- Não há ESLint nem Prettier. Siga o estilo do arquivo.
- Não rode `cargo fmt` no projeto todo: vários arquivos ainda não seguem o `rustfmt` e o diff ficaria cheio de ruído. O `rustfmt` também percorre os módulos declarados no arquivo; revise o diff e mantenha só a formatação do que você alterou.

### Adicionar ou alterar um comando Tauri

1. Implemente a função com `#[tauri::command]` no módulo da área, ou em `src-tauri/src/lib.rs` se ela coordenar várias áreas. Registre-a em `generate_handler!`, em `lib.rs` (como `modulo::comando` quando estiver em um módulo).
2. Crie a função correspondente em `src/lib/tauri.ts` e ajuste os tipos em `src/types/index.ts` ou no módulo da área.
3. Se os testes de interface chegarem ao comando, simule-o em `tests/studio/tauri.mjs`. Comandos sem simulação fazem o teste falhar.
4. Se usar uma API de plugin do Tauri ainda não liberada, inclua a permissão em `src-tauri/capabilities/default.json`.

## Restrições que devem ser preservadas

- **Figma offline:** a leitura e a gravação de `.fig` não usam a API do Figma nem token.
- **Canvas e Code separados:** cada área tem sessão ACP, histórico e permissões próprios, com um pedido por vez. A ponte MCP só edita o Canvas durante um pedido de design; em Code, é somente leitura.
- **Arquivos do repositório:** caminhos relativos ao repositório selecionado, vindos do agente ou da interface, passam pelas funções de `src-tauri/src/acp/files.rs`, que rejeitam travessia de diretórios e links simbólicos. A regra não se aplica aos arquivos `.fig` que a pessoa escolhe nos diálogos.
- **Navegador:** a porta CDP e o caminho do executável ficam no lado nativo. Mantenha a validação de URL local, as portas reservadas e o limite de tamanho em `src-tauri/src/browser.rs`.
- **Recuperação de capturas:** refazer uma captura nunca repete cliques, navegação ou recarga.
- **Dados sensíveis:** não exponha credenciais, variáveis de ambiente ou argumentos de servidores na interface, nos logs ou nos testes.

## Não altere sem um pedido explícito

- **Identificadores do Figmify** (`dev.figmify.app`, `.figmify/`, `figmify.connect.json`, chaves `figmify.*` de `localStorage`, metadados `figmify` do `.fig`). Mantenha consistência entre sistema operacional, permissões, backend e interface.
- **Referências de teste** em `src-tauri/tests/fixtures/` e `tests/storybook/snapshots/`. Não as regenere para fazer um teste passar. O procedimento para mudanças intencionais está no README.
- **Arquivos gerados ou locais:** `dist/`, `storybook-static/`, `test-results/`, `src-tauri/target/`, `src-tauri/gen/` e `.worktrees/`, que contém outras branches.

## Git

- Confira `git status` antes de começar e preserve mudanças que não são suas.
- Faça commit ou push somente quando for pedido.
- Mensagens em inglês no formato Conventional Commits, como `fix(figma): ...` ou `feat(projects): ...`.
- Não versione arquivos `.fig` privados, credenciais ou saídas de `.figmify/`.
- Ao mudar um comportamento descrito no README, atualize o texto na mesma mudança.
