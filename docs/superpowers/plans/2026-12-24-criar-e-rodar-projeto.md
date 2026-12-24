# Criar e rodar um projeto web: plano de implementação

> **Para agentes:** SUB-SKILL OBRIGATÓRIA: use superpowers:subagent-driven-development ou superpowers:executing-plans para executar tarefa por tarefa. Os passos usam caixas (`- [ ]`).

**Objetivo:** criar um app React executável junto com o design e rodá-lo com um clique, também em repositórios NPM existentes.

**Arquitetura:** o Rust monta o projeto a partir de arquivos embutidos no binário e do perfil escolhido. A instalação vira uma etapa do `DevServerManager`, com aprovação e cancelamento próprios. No frontend, um único controlador sobe para `App` e alimenta o botão da barra superior, o controle de **Code** e o **Navegador**.

**Tecnologias:** Rust, Tauri v2, React 19, TypeScript, Vite, Playwright. Novas dependências Rust: `include_dir` 0.7 e `node-semver` 2. No app gerado: Vite 8, Tailwind v4 ou MUI, `@mswjs/interceptors`.

**Spec:** [Criar e rodar um projeto web](../specs/2026-12-24-criar-e-rodar-projeto-design.md), aprovada em 24/12/2026 com as recomendações.

## Restrições globais

- Node.js mínimo dos projetos criados: **22.12**. Em repositórios existentes, basta que exista.
- Gerenciador dos projetos criados: **npm**, com `package-lock.json` do modelo. Versões exatas, sem `^`.
- Nenhum arquivo existente é substituído. Nada sobra no disco quando a criação falha.
- Executáveis vêm de fora do repositório, com argumentos fixos e sem shell. A interface nunca envia comando, caminho, PID ou porta.
- Repositório externo só executa código após confirmação.
- Registros de aprovação guardam apenas hashes e datas.
- Caminhos do repositório passam por `src-tauri/src/acp/files.rs`. A exceção é a leitura de `node_modules`, que segue links do pnpm e de workspaces, desde que o destino fique dentro do repositório.
- Textos em português do Brasil. Código, comentários e testes em inglês. `invoke` só em `src/lib/tauri.ts`.
- Sem `cargo fmt` no projeto todo. Não regenerar referências de teste.
- Todo comando novo segue a skill `tauri-ipc-command`. Leia o `AGENTS.md` da pasta antes de editar.
- **Commits:** o `AGENTS.md` só permite commit quando pedido. Cada tarefa traz a mensagem sugerida. Se o usuário não autorizar commits ao escolher a execução, pare no diff revisável. A spec e este plano ainda não têm commit: uma worktree nova só os recebe depois dessa autorização.

## Foco da revisão

Situações que a spec implica e que mais atrapalhariam uma pessoa. Cada uma tem teste na tarefa indicada.

1. Fechar o app ou cancelar no meio da instalação: o próximo **Rodar projeto** instala de novo e não trata a pasta incompleta como pronta (tarefa 6).
2. Clicar duas vezes em **Rodar projeto** ou trocar de projeto durante a instalação: há um só processo e nenhum app antigo é aberto (tarefas 8 e 10).
3. Monorepo pnpm, com pacotes por link e dependências na raiz: não aparece **Atualizar e rodar** sem motivo (tarefa 5).
4. Pasta com espaço e acento, como “Portal da Ação”: instala, compila e abre (tarefa 2).
5. Porta 5173 ocupada por outro projeto: o app novo sobe em outra porta, e o endereço aberto é o dele (tarefa 2).

## Diferença em relação à spec

A spec diz que confirmar uma dependência nova renova todas as aprovações do projeto. Aqui, a da prévia de **Componentes** só é renovada se o `vite.config` ainda for o original. Esse arquivo executa código, e a frase “passou a usar 1 biblioteca” não informaria que ele mudou.

## Arquivos

| Arquivo | Responsabilidade |
| --- | --- |
| `src-tauri/templates/web/common/` | Arquivos iguais em todos os apps |
| `src-tauri/templates/web/stacks/{tailwind,shadcn,cupertino,mui}/` | `package.json`, lock, configuração, estilos, `App.tsx` e componentes de cada base |
| `src-tauri/templates/web/profiles/acme-ds/` | Componentes do Acme sobre a base `tailwind` |
| `src-tauri/src/workspace/web_app/mod.rs` | Escolhe a base e monta a lista de arquivos |
| `src-tauri/src/workspace/web_app/theme.rs` | CSS do tema, contraste e nome npm |
| `src-tauri/src/workspace/web_app/tests.rs` | Testes rápidos e a suíte com internet |
| `scripts/test-web-app.mjs` | Instala, compila e abre um app gerado |
| `src-tauri/src/dev_server/dependencies.rs` | Estado de `node_modules`, só por leitura |
| `src-tauri/src/dev_server/install.rs` | Plano de instalação, aprovação e diagnóstico |
| `src-tauri/src/dev_server/environment.rs` | Verificação de Node.js, gerenciador e Chrome |
| `src/agent/runProject.ts` | Estados e textos puros |
| `src/agent/useRunProject.ts` | Sequência confirmar, instalar, iniciar e abrir |
| `src/shell/RunProject.tsx` | Botão, menu e diálogos |
| `tests/runProject.test.mjs`, `tests/studio/run-project.spec.mjs` | Testes da interface |

---

### Tarefa 1: confirmar a biblioteca de mocks

É um experimento descartável, em uma pasta temporária fora do repositório. O resultado atualiza a spec.

**Produz:** a decisão entre `@mswjs/interceptors` e um substituto, usada na tarefa 3.

- [ ] **Passo 1:** criar um app Vite 8 + React com `@mswjs/interceptors` e este desenho:
  - `src/mocks/boot.ts` cria `new BatchInterceptor({ name: "mocks", interceptors: browserInterceptors })`, com `browserInterceptors` de `@mswjs/interceptors/presets/browser`, registra `on("request", …)` e chama `apply()`, tudo de forma síncrona. Sem `await` no topo do módulo, porque o navegador não espera um módulo assíncrono antes do seguinte.
  - `vite.config.ts` tem um plugin `{ name: "dev-mocks", apply: "serve", configResolved, transformIndexHtml }` que insere no início do `head` um script de módulo para `src/mocks/boot.ts`, com o `base` resolvido como prefixo. O app não pode fixar `/src/…`, porque a prévia de **Componentes** respeita o `base` do projeto.
- [ ] **Passo 2:** conferir `fetch`, `XMLHttpRequest` e Axios contra `https://api.exemplo.invalid/x`:

| Onde | Como |
| --- | --- |
| Chrome | Navegador do Figmify, em `pnpm tauri:dev` |
| Prévia de **Componentes** | **Iniciar prévia real** no mesmo app |
| Prévia com `base: "/loja/"` | **Iniciar prévia real** no mesmo app |
| Montagem isolada | **Analisar todos**, com um componente ausente da página que chama a API ao montar |

- [ ] **Passo 3:** rodar `vite build` e confirmar que `dist/` não contém o texto do mock.
- [ ] **Passo 4:** registrar o resultado na seção **Base dos mocks** da spec. O caminho está aprovado se as três chamadas funcionarem no Chrome e na prévia, com e sem `base`. Se só a montagem isolada falhar, manter a biblioteca e registrar a limitação. Se falhar no Chrome ou na prévia, **parar e consultar o usuário** antes da tarefa 3.

Mensagem: `docs(spec): record mock interception findings`

---

### Tarefa 2: gerar um app executável

**Arquivos:** criar `templates/web/common/`, `templates/web/stacks/tailwind/`, `templates/web/profiles/acme-ds/`, `workspace/web_app/{mod,theme,tests}.rs` e `scripts/test-web-app.mjs`. Alterar `src-tauri/{Cargo.toml,build.rs}`, `workspace/mod.rs` e `package.json`.

**Produz:**

```rust
pub(crate) struct WebFile { pub path: String, pub bytes: Vec<u8> }
pub(crate) enum Stack { Tailwind, Shadcn, Cupertino, Mui }
pub(crate) fn stack_for(ds: &DesignSystemProfile) -> Stack;
pub(crate) fn render(name: &str, ds: &DesignSystemProfile) -> AppResult<Vec<WebFile>>;
// theme.rs
pub(crate) const THEME_FILE: &str = "src/styles/theme.css";
pub(crate) fn package_name(name: &str) -> String;
pub(crate) fn readable_on(hex: &str) -> &'static str; // "#000000" | "#FFFFFF"
pub(crate) fn theme_css(ds: &DesignSystemProfile) -> String;
```

Regras que os testes não revelam sozinhos:

- `stack_for`: `shadcn-ui` → `Shadcn`; `cupertino-ui` → `Cupertino`; `spec == "material-design"` ou `styling == "mui_sx"` → `Mui`; o resto → `Tailwind`. Nesta tarefa, `render` das outras três bases retorna `AppError::InvalidInput`.
- Os arquivos vêm de `include_dir!`. `build.rs` emite `cargo:rerun-if-changed=templates/web`, para que um arquivo novo entre no binário. `_gitignore` vira `.gitignore` ao gravar. Camadas posteriores prevalecem: comum, base, perfil.
- Valores dinâmicos ficam só em `package.json` e `package-lock.json` (via `serde_json`), `index.html` (`<title>` com escape HTML), `README.md` e `src/project.ts`, que exporta `project = { name, designSystem, brand, brandForeground } as const` com strings em JSON.
- `theme_css` declara `--brand` e `--brand-foreground` em `:root` e, depois, os `reference_tokens` aceitos. Nome aceito: `^--[A-Za-z0-9][A-Za-z0-9-]{0,63}$`. Cor aceita: hexadecimal de 3, 4, 6 ou 8 dígitos, ou `rgb`, `hsl` e `oklch` só com números, `%`, `.`, `,`, `/`, `-` e espaço. Dimensão aceita: número com `px`, `rem`, `em` ou `%`. O resto é omitido, e o primeiro nome repetido vence. Cor de marca inválida usa `#6366F1`.
- `package.json`: `"private": true`, `"type": "module"`, `"engines": {"node": ">=22.12.0"}`, scripts `dev: "vite"`, `build: "tsc -b && vite build"` e `preview: "vite preview"`. Versões verificadas em 24/12/2026: `vite` 8.4.6, `react` e `react-dom` 19.3.1, `@vitejs/plugin-react` 6.4.0, `tailwindcss` e `@tailwindcss/vite` 4.3.5, `typescript` 7.1.2, `@types/react` 19.3.4, `@types/react-dom` 19.3.0, `@types/node` 22.20.8 e `@mswjs/interceptors` 0.45.16.
- `tsconfig.json`: modo estrito e `"paths": {"@/*": ["./src/*"]}`, sem `baseUrl`. O mesmo alias vai em `vite.config.ts`, sem `strictPort`.
- Os componentes do Acme seguem exatamente as props de `sample_workbench_catalog()`.
- `common/AGENTS.md` diz onde ficam componentes, tokens, `api/openapi.yaml` e `src/mocks/`, e pede para reaproveitar o contrato quando duas telas usam o mesmo dado.

- [ ] **Passo 1: testes rápidos em `web_app/tests.rs`**

```rust
#[test]
fn package_names_are_valid_for_npm() {
    for (input, expected) in [
        ("Portal da Ação", "portal-da-acao"), ("  Loja_2.0 ", "loja_2.0"),
        ("../x", "x"), ("🚀", "projeto-web"), ("node_modules", "projeto-web"),
    ] { assert_eq!(package_name(input), expected); }
    assert!(package_name(&"a".repeat(400)).len() <= 214);
}

#[test]
fn hostile_names_and_tokens_never_become_code() {
    let mut ds = builtin("acme-ds");
    ds.brand_color = "red;}</style><script>".into();
    ds.reference_tokens = vec![
        token("--ok", "color", "#12AB78"),
        token("--x;}body{", "color", "#000000"),
        token("--url", "color", "url(https://x.invalid)"),
    ];
    let files = render(r#"</title><script>alert("x")</script>`${1}`"#, &ds).unwrap();
    let css = text(&files, "src/styles/theme.css");
    assert!(css.contains("--ok: #12AB78;") && css.contains("--brand: #6366F1;"));
    assert!(!css.contains("url(") && !css.contains("body{") && !css.contains("<"));
    assert!(!text(&files, "index.html").contains("<script>alert"));
    serde_json::from_str::<Value>(&text(&files, "package.json")).unwrap();
}

#[test]
fn light_brands_receive_dark_text() {
    assert_eq!(readable_on("#E4E4E7"), "#000000");
    assert_eq!(readable_on("#1560BD"), "#FFFFFF");
}
```

Acrescentar `templates_never_ship_build_output`: nenhum caminho embutido contém `node_modules`, `dist` ou `.DS_Store`. `builtin`, `token` e `text` são auxiliares do próprio arquivo.

- [ ] **Passo 2:** `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib web_app` deve falhar por funções inexistentes. Rode uma vez sem `--locked` para registrar as novas dependências no `Cargo.lock`.
- [ ] **Passo 3:** implementar `theme.rs` e `mod.rs`, criar a base `tailwind` e os componentes do Acme. Gerar o lock com `npm install --package-lock-only` em uma cópia temporária.
- [ ] **Passo 4:** repetir o comando do passo 2. Deve passar.
- [ ] **Passo 5: suíte com internet.** Criar o teste ignorado `generated_apps_install_build_and_run`, sob `feature = "integration-inputs"`. Ele grava cada perfil em `<temp>/Portal da Ação <id>` e executa `node scripts/test-web-app.mjs <pasta>` em uma thread por perfil. Nesta tarefa: `acme-ds` e um perfil personalizado sem componentes. O script:
  1. roda `npm install --no-audit --no-fund --ignore-scripts`, os mesmos argumentos do produto, exige que `package.json` e `package-lock.json` continuem iguais e roda `npm run build`;
  2. ocupa a porta 5173 com um servidor próprio, se ela estiver livre;
  3. inicia `npm run dev`, lê a URL na saída e exige uma porta diferente de 5173;
  4. abre a página no Chromium do Playwright e espera o `h1` com o nome do projeto, sem erros no console;
  5. confere que cada nome em `optionalDependencies` de qualquer entrada do lock tem a própria entrada, o que cobre Rolldown, Lightning CSS, Tailwind e TypeScript em todas as plataformas;
  6. encerra o grupo de processos, inclusive em caso de falha.
- [ ] **Passo 6:** acrescentar em `package.json` o script `test:template`:
  `cargo test --locked --manifest-path src-tauri/Cargo.toml --features integration-inputs --lib web_app::tests::generated_apps_install_build_and_run -- --ignored --nocapture`. Rodar. Os dois apps devem abrir.

Mensagem: `feat(projects): render a runnable React app for each project`

---

### Tarefa 3: base dos mocks no app gerado

**Arquivos:** criar `common/src/mocks/{boot,handlers,match}.ts`, `common/api/openapi.yaml` e `common/.env.example`. Alterar `App.tsx`, `vite.config.ts` e o lock da base, `scripts/test-web-app.mjs`, `web_app/tests.rs` e `fast_refresh/mod.rs`, onde `inspect` e `Plan` passam a `pub(crate)`.

**Consome:** o desenho confirmado na tarefa 1.

**Produz, dentro do app:**

```ts
export interface MockRoute { method: string; path: string; respond: () => { status: number; body: unknown } }
export const routes: MockRoute[];                                // handlers.ts
export function shouldMock(url: URL, origin: string): boolean;   // match.ts
```

`shouldMock` é verdadeiro para `http` e `https` quando a origem é diferente ou o caminho é `/api` ou começa com `/api/`. Todo o resto passa. Uma chamada interceptada sem rota responde `501` com `{ "error": "Sem resposta de exemplo para GET /api/x" }` e escreve a mesma frase em `console.error`. Com `VITE_API_MODE=real`, `boot.ts` não aplica nada.

- [ ] **Passo 1:** ampliar `scripts/test-web-app.mjs` com estas verificações, que devem falhar:
  - a página mostra os três itens fictícios de `GET /api/exemplo`;
  - `fetch("/api/inexistente")` e `fetch("https://api.exemplo.invalid/x")` recebem `501`, sem requisição de rede correspondente no Playwright;
  - `XMLHttpRequest` para `/api/exemplo` recebe os mesmos itens;
  - `fetch("/src/project.ts")` chega ao Vite;
  - `dist/` não contém o texto do primeiro item de exemplo;
  - com `VITE_API_MODE=real`, `/api/exemplo` não devolve os itens.
- [ ] **Passo 2:** implementar os arquivos e fazer a lista da página inicial consumir a API. A página trata carregamento, vazio e erro.
- [ ] **Passo 3:** acrescentar em `web_app/tests.rs` o teste `fast_refresh_is_already_configured`: grava o app e exige `fast_refresh::inspect(root)` igual a `Ok(None)`.
- [ ] **Passo 4:** rodar `pnpm test:template` e `pnpm test:rust`. Devem passar.

Mensagem: `feat(projects): add in-page API mocks to generated apps`

---

### Tarefa 4: bases shadcn, Cupertino e Material

**Arquivos:** criar `stacks/{shadcn,cupertino,mui}/`. Alterar `web_app/{mod,tests}.rs`, `design_systems/mod.rs`, `scripts/test-web-app.mjs` e `.github/workflows/tests.yml`.

**Produz:** `render` para os quatro perfis incluídos e `pub(crate) fn unresolved_imports(ds: &DesignSystemProfile, root: &Path) -> Vec<String>`. A função recebe os `import_path` do catálogo e do Code Connect, sem repetição e em ordem alfabética, e devolve os que não existem:

- `@/x` existe se houver `src/x` com `.tsx`, `.ts`, `/index.tsx` ou `/index.ts`;
- pacote existe se o nome estiver em `dependencies` ou `devDependencies` do `package.json`.

Decisões por base:

- **shadcn:** `radix-ui` 1.9.1, `class-variance-authority` 0.7.1, `clsx` 2.1.1, `tailwind-merge` 3.7.3, `src/lib/utils.ts` com `cn()` e `components.json`. `Button` aceita `asChild`. `Card` exporta também `CardHeader`, `CardTitle`, `CardDescription` e `CardContent`; `Alert` exporta `AlertTitle` e `AlertDescription`.
- **Cupertino:** `@base-ui/react` 1.10.0 no lugar do Radix. `Button` aceita `render`, nunca `asChild`. `SegmentedControl` usa Base UI.
- **Material:** `@mui/material` 9.6.0, `@emotion/react` 11.14.0 e `@emotion/styled` 11.14.1, sem Tailwind. `src/theme.ts` cria o tema a partir de `project.brand`.
- O `Card` do catálogo Material declara `label` e `value`, que o MUI não aceita. Trocar por `children`, com o mesmo texto de exemplo. Nos catálogos shadcn e Cupertino, os componentes gerados aceitam `label` e `value`.

- [ ] **Passo 1:** escrever os testes que devem falhar:

```rust
#[test]
fn every_builtin_import_exists_in_its_own_app() {
    for ds in DesignSystemStore::with_builtin_presets().profiles {
        let dir = tempfile::tempdir().unwrap();
        write_all(dir.path(), &render("Loja", &ds).unwrap());
        assert_eq!(unresolved_imports(&ds, dir.path()), Vec::<String>::new(), "{}", ds.id);
    }
}

#[test]
fn another_profile_reports_what_the_app_lacks() {
    let dir = tempfile::tempdir().unwrap();
    write_all(dir.path(), &render("Loja", &builtin("shadcn-ui")).unwrap());
    let missing = unresolved_imports(&builtin("material-design-3"), dir.path());
    assert!(missing.contains(&"@mui/material/Button".to_owned()));
}
```

- [ ] **Passo 2:** na suíte com internet, incluir os quatro perfis e gravar `src/catalog.check.tsx` antes do build. O arquivo importa cada item conforme `export_type` e o renderiza com o valor padrão de cada prop e com cada valor de `options`. O `tsc` prova variantes e props. Incluir à mão `<Button asChild><a href="/">x</a></Button>` no shadcn e `<Button render={<a href="/" />}>x</Button>` no Cupertino.
- [ ] **Passo 3:** criar as três bases com seus locks e corrigir o catálogo Material.
- [ ] **Passo 4:** criar no CI o job `template`, separado de `checks`, com `timeout-minutes: 20`, que instala as dependências e o Chromium e roda `pnpm test:template`.
- [ ] **Passo 5:** rodar `pnpm test:rust`, `pnpm test:template` e `pnpm test:studio`. Devem passar.

Mensagem: `feat(projects): support shadcn, Cupertino and Material app stacks`

---

### Tarefa 5: descobrir se é preciso instalar

**Arquivos:** criar `dev_server/dependencies.rs`. Alterar `dev_server/{mod,tests}.rs`.

**Produz:**

```rust
#[derive(Serialize)] #[serde(rename_all = "kebab-case")]
pub(crate) enum DependencyState { Ready, Missing, Outdated, Unknown }
pub(crate) struct Dependencies { pub state: DependencyState, pub packages: Vec<String> }
pub(crate) fn inspect(root: &Path, cwd_relative: &str) -> Dependencies;
```

Regras: sem `node_modules` na raiz nem no pacote, `Missing`. Com `.pnp.cjs` ou `.pnp.loader.mjs`, `Unknown`. Nos demais casos, conferir `dependencies` e `devDependencies` da raiz e do pacote do script, procurando primeiro no pacote e depois na raiz. Pacote ausente ou versão fora do intervalo entra em `packages`, com no máximo 20 nomes, e o estado vira `Outdated`. Especificações que não são intervalo semver (`workspace:`, `file:`, `git+`, `catalog:`, `npm:`, `latest`) exigem só a presença. Um link é aceito quando o destino canônico fica dentro do repositório, mesmo fora de `node_modules`, como `packages/ui` em um workspace. Destino fora do repositório ou JSON ilegível resulta em `Unknown`, sem ler o arquivo. Se outro pacote estiver comprovadamente ausente, prevalece `Outdated`. Opcionais e peers são ignorados.

- [ ] **Passo 1:** escrever os testes que devem falhar. Auxiliar: `installed(root, name, version)`.

| Teste | Situação | Esperado |
| --- | --- | --- |
| `missing_without_node_modules` | só `package.json` | `Missing` |
| `terminal_install_counts_as_ready` | pacotes corretos, sem registro do Figmify | `Ready` |
| `new_dependency_is_listed` | `zod` declarado e ausente | `Outdated`, `["zod"]` |
| `range_mismatch_is_outdated` | `react` `^19.0.0`, instalado 18.3.1 | `Outdated`, `["react"]` |
| `pnpm_workspace_links_are_ready` | link real de `apps/web/node_modules/next` para `node_modules/.pnpm/…` na raiz | `Ready` |
| `local_workspace_packages_are_ready` | link real para `packages/ui` | `Ready` |
| `hoisted_packages_are_ready` | dependência só na raiz do monorepo | `Ready` |
| `non_semver_specs_only_need_presence` | cada prefixo acima | `Ready` |
| `links_leaving_the_repository_are_unknown` | link real para outra pasta temporária | `Unknown` |
| `yarn_pnp_is_unknown` | `.pnp.cjs` | `Unknown` |

- [ ] **Passo 2:** `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib dev_server` deve falhar.
- [ ] **Passo 3:** implementar com `node_semver::{Range, Version}`.
- [ ] **Passo 4:** repetir o comando. Deve passar.

Mensagem: `feat(dev-server): detect missing and outdated dependencies statically`

---

### Tarefa 6: aprovação da instalação e criação do projeto

**Arquivos:** criar `dev_server/install.rs`. Alterar `dev_server/{mod,detect,trust}.rs`, `storybook/preview.rs`, `workspace/project.rs` e `lib.rs` (`start_project`).

**Consome:** `web_app::render`, `THEME_FILE` e `dependencies::inspect`.

**Produz:**

```rust
#[serde(rename_all = "camelCase")]
pub(crate) struct InstallPlan {
    pub state: DependencyState, pub packages: Vec<String>, pub display_command: String,
    pub trusted: bool, pub created: bool, pub revision: String,
    #[serde(skip)] pub manifests: String, // hash of every package.json
    #[serde(skip)] pub manager: PackageManager, #[serde(skip)] pub args: Vec<&'static str>,
}
pub(crate) struct InstallStore; // local() | at(path) nos testes
impl InstallStore {
    pub fn approve(&self, root: &Path, revision: &str) -> AppResult<()>;
    pub fn approve_created(&self, root: &Path, revision: &str) -> AppResult<()>;
    pub fn begin(&self, root: &Path, before: &InstallPlan) -> AppResult<()>;
    pub fn finish(&self, root: &Path, before: &InstallPlan, after: &InstallPlan) -> AppResult<()>;
}
pub(crate) fn needs_approval(target: &DevServerTarget, force_install: bool) -> bool;
pub(crate) fn plan(root: &Path, cwd: &str, manager: PackageManager, store: Option<&InstallStore>) -> InstallPlan;
pub(crate) fn trust_created_project(root: &Path) -> AppResult<()>; // dev_server/mod.rs
```

`DevServerTarget` ganha `install: InstallPlan`, e `dependencies_installed` passa a ser `state != Missing`.

- **Registro:** `dev.figmify.app/install-trust-v1.json`, com o mesmo formato e limite de `TrustStore`. Cada entrada guarda `fingerprint`, `approved_at`, `started_at` opcional, `created` e, nos criados, os hashes da revisão e do `vite.config` originais.
- **Revisão:** hash da raiz canônica, do gerenciador, dos `package.json` da raiz e dos workspaces e do lock.
- **Instalação interrompida:** `begin` grava `started_at`, e `finish` o remove. `finish` só aprova a revisão resultante se `manifests` não mudou, já que o gerenciador pode atualizar o lock. Um `package.json` editado durante a instalação exige nova confirmação. Com `started_at` presente, o estado é `Missing`, exceto se `node_modules/.package-lock.json`, `.modules.yaml`, `.yarn-integrity` ou `.yarn-state.yml` for mais novo que ele, sinal de que alguém concluiu no terminal.
- **Quando confirmar:** `needs_approval` é `!target.trusted || (will_install && !install.trusted)`, com `will_install` igual a `force_install` ou estado `Missing` ou `Outdated`. Dependências já instaladas no terminal não pedem confirmação, porque nada será instalado.
- **Argumentos:** npm `install --no-audit --no-fund`, com `--ignore-scripts` só enquanto a revisão for a original de um projeto criado; pnpm `install --no-frozen-lockfile --config.confirmModulesPurge=false`; yarn e bun `install`.
- **Projeto criado:** `trust_created_project` aprova o script `root:dev`, a instalação e a prévia de **Componentes**. `start_project` a chama depois de criar. Uma falha aqui não desfaz a criação; apenas haverá confirmação ao rodar.
- **Renovação:** ao aprovar uma nova instalação em projeto criado, renovar a prévia de **Componentes** somente se o `vite.config` ainda for o original.
- **Criação:** `create` grava o design, depois `web_app::render(name, &ds)`, e aponta `ds.token_config.target_files` para `THEME_FILE`. Uma estrutura `Created` registra cada arquivo e pasta. Em caso de erro, remove só esses arquivos e pastas vazias, na ordem inversa. Gravar com `fs_atomic::write_atomic`.

- [ ] **Passo 1:** escrever os testes que devem falhar:

| Teste | Prova |
| --- | --- |
| `created_projects_include_a_runnable_app` | Os três modos de criação têm `package.json`, `src/App.tsx` e `Telas.fig`; o catálogo aberto contém `Button` do repositório |
| `failed_creation_removes_only_its_own_files` | Erro forçado após alguns arquivos; um arquivo criado por outra pessoa na pasta permanece |
| `created_projects_start_trusted_but_copies_do_not` | `trusted` e `created` na pasta original; ambos falsos na cópia |
| `changing_dependencies_scripts_or_lock_requires_approval` | Cada alteração torna `trusted` falso |
| `interrupted_install_is_missing_until_someone_finishes_it` | `begin` sem `finish`, com `node_modules` completo na aparência; depois, marcador mais novo |
| `ready_projects_with_a_new_lock_do_not_prompt` | Lock diferente, script igual e estado `Ready` |
| `manifest_edited_during_install_is_not_approved` | Lock alterado é aprovado; `package.json` alterado, não |
| `only_the_original_template_skips_install_scripts` | `--ignore-scripts` some depois da primeira mudança |
| `edited_vite_config_is_not_reapproved` | Aprovar a instalação não libera a prévia |
| `ledger_never_stores_paths_or_package_names` | O JSON não contém a pasta nem `zod` |

- [ ] **Passo 2:** rodar `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib` e confirmar as falhas esperadas.
- [ ] **Passo 3:** implementar. Os testes existentes de criação e de confiança devem continuar iguais, exceto pela contagem de arquivos.
- [ ] **Passo 4:** repetir o comando. Deve passar.

Mensagem: `feat(projects): create runnable projects with scoped install approval`

---

### Tarefa 7: verificar o ambiente

**Arquivos:** criar `dev_server/environment.rs`. Alterar `dev_server/runner.rs`, `browser/mod.rs`, `lib.rs`, `src/lib/tauri.ts`, `src/agent/devServer.ts` e `tests/studio/tauri.mjs`.

**Produz:** o comando `project_environment(target_id: String) -> EnvironmentReport`, em `src/lib/tauri.ts` como `projectEnvironment(targetId)`:

```ts
export interface ToolStatus { name: string; ok: boolean; version: string | null; required: string | null; helpUrl: string }
export interface EnvironmentReport { node: ToolStatus; manager: ToolStatus; chrome: ToolStatus }
```

- O Node.js é o mesmo que `resolve_binary_outside_repo("node", root)` devolve, consultado com `--version` e limite de 5 segundos.
- `required` vem de `engines.node`. Só bloqueia (`ok: false`) em projetos criados. Nos demais, é informativo.
- `chrome.ok` usa `chrome_executable()`, exposta como `pub(crate)`.
- Endereços fixos no Rust: `https://nodejs.org/pt-br/download`, `https://pnpm.io/installation`, `https://yarnpkg.com/getting-started/install`, `https://bun.sh/docs/installation` e `https://www.google.com/chrome/`.
- Extrair `fn newest_node_first(Vec<PathBuf>) -> Vec<PathBuf>` em `runner.rs`, com comparação numérica.

- [ ] **Passo 1:** escrever os testes que devem falhar:
  - `newest_node_first` ordena `v9.11.2`, `v24.1.0`, `v22.12.0` como 24, 22, 9;
  - Node 20 bloqueia projeto criado e não bloqueia repositório externo;
  - um `node` dentro do repositório nunca é usado;
  - saída inesperada de `--version` resulta em `version: null`, sem erro.
- [ ] **Passo 2:** implementar o comando, o tipo e a simulação com `window.projectEnvironment`.
- [ ] **Passo 3:** rodar `pnpm test:rust`, `pnpm check:harness` e `pnpm build`. Devem passar.

Mensagem: `feat(dev-server): report Node, package manager and Chrome availability`

---

### Tarefa 8: instalar e iniciar em sequência

**Arquivos:** alterar `dev_server/{mod,install,runner,tests}.rs`, `lib.rs`, `src/lib/tauri.ts`, `src/agent/devServer.ts` e `tests/studio/tauri.mjs`.

**Produz:**

```rust
DevServerStatus::Installing // "installing"
async fn run_project(target_id: String, revision: String, install_revision: String, approve: bool, force_install: bool) -> AppResult<DevServerSnapshot>;
async fn install_dependencies(target_id: String) -> AppResult<DevServerSnapshot>; // exige aprovação já registrada
DevServerSnapshot::suggest_install: bool
ManagedAppState::node_modules: Arc<tokio::sync::Mutex<()>>
```

Em `tauri.ts`: `runProject(targetId, revision, installRevision, approve, forceInstall)` e `installDependencies(targetId)`.

- `run_project` relê o plano e recusa revisões antigas. Se `needs_approval` for falso ou vier `approve`, registra as aprovações, instala se o estado for `Missing` ou `Outdated` ou vier `force_install`, e inicia. Com `Ready` ou `Unknown`, vai direto ao início.
- `suggest_install` fica verdadeiro quando o início falha com estado `Unknown` ou com o diagnóstico de dependência ausente. É o que permite oferecer a instalação quando não foi possível verificar antes.
- A instalação ocupa `InnerState::process`, como o servidor. Assim **Cancelar**, trocar de projeto e sair já a encerram. `stop_dev_server` precisa conseguir o `op_lock`, então o comando retorna logo após iniciar o processo e não segura a trava durante a instalação.
- **Passagem para o início:** a tarefa de espera só recolhe o processo e o retira de `InnerState::process`, como já faz a do servidor. Quem continua é outra tarefa, criada com `tokio::spawn` e **não** guardada em `RunningProcess`: ela obtém o `op_lock`, confere `run_seq`, chama `finish`, libera a trava de `node_modules` e chama `start_target_locked`. A tarefa de espera não pode fazer isso, porque `Drop` a aborta e `stop_locked` espera por ela com o `op_lock` em mãos.
- `start_target_locked` e `begin_target` recebem `keep_logs: bool`, pois hoje `begin_target` apaga a saída. Só a continuação passa `true`.
- Uma segunda chamada com o mesmo alvo em `Installing` ou `Starting` devolve o estado atual, sem novo processo.
- Limite de 10 minutos. O encerramento usa `terminate_child`.
- **Trava com o agente:** `send_prompt` em modo Code obtém `node_modules` com `try_lock_owned` até o fim do turno, ou falha com “Aguarde a instalação das dependências para enviar o pedido.” A instalação obtém a mesma trava pela duração do processo, ou falha com “O agente está alterando o projeto. A instalação começa quando ele terminar.” O chat do Canvas não usa a trava.
- `install::diagnose(logs) -> String`:

| Sinal na saída | Mensagem |
| --- | --- |
| `ENOTFOUND`, `EAI_AGAIN`, `ETIMEDOUT`, `ECONNREFUSED`, `ERR_SOCKET_TIMEOUT` | “Não foi possível baixar as dependências. Confira a internet e tente novamente.” |
| `ENOSPC` | “Não há espaço em disco para instalar as dependências.” |
| `EACCES`, `EPERM` | “O Figmify não tem permissão para gravar na pasta do projeto.” |
| Outro | “Não foi possível instalar as dependências. Veja os detalhes.” |

Para testar sem internet, isolar a execução atrás de uma função que recebe o executável e o `PATH`, e usar um programa falso gravado em pasta temporária.

- [ ] **Passo 1:** escrever os testes que devem falhar:
  - `installs_once_then_starts`: um processo de instalação, depois `Starting`, com os logs das duas etapas;
  - `repeated_run_keeps_a_single_process`;
  - `cancel_during_install_never_starts_the_server`, sem processo filho restante;
  - `cancel_as_install_finishes_returns_promptly`: `stop` chamado entre o fim do processo e o início do servidor retorna em menos de 1 segundo e nada inicia;
  - `failed_start_with_unverified_dependencies_suggests_install`, e `force_install` instala mesmo assim;
  - `install_logs_survive_the_server_start`;
  - `project_switch_during_install_drops_the_pending_start`;
  - `unapproved_or_stale_requests_never_spawn`;
  - `failed_install_reports_the_cause_and_stays_retryable`;
  - `code_turn_and_install_exclude_each_other` e `canvas_turn_is_allowed_during_install`;
  - `install_output_redacts_credentials`.
- [ ] **Passo 2:** `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib` deve falhar.
- [ ] **Passo 3:** implementar comandos, tipos e simulação. No mock, `window.installSteps` controla sucesso, falha ou espera.
- [ ] **Passo 4:** rodar `pnpm test:rust`, `pnpm check:harness`, `pnpm build` e `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored`. Devem passar.

Mensagem: `feat(dev-server): install dependencies before starting the project`

---

### Tarefa 9: um controlador para a tela inteira

**Arquivos:** criar `src/agent/runProject.ts` e `tests/runProject.test.mjs`. Alterar `useDevServer.ts`, `App.tsx` e `CodeWorkspace.tsx`.

**Produz:**

```ts
export type RunPhase = "hidden" | "ready" | "update" | "waiting-agent" | "installing" | "starting" | "running" | "choose" | "failed";
export function runPhase(snapshot: DevServerSnapshot, target: DevServerTarget | null, queued: boolean): RunPhase;
export function needsApproval(target: DevServerTarget, forceInstall: boolean): boolean;
export function installSummary(install: InstallPlan): string;
export function landsInCode(documents: number, plan: DevServerPlan | null): boolean;
```

- `choose` corresponde a `available`, quando há um Vite externo. `queued` indica um pedido aguardando o agente.
- `needsApproval` repete a regra da tarefa 6 para a interface decidir se mostra o diálogo. O Rust continua sendo quem autoriza.
- `installSummary`: “O projeto passou a usar 1 biblioteca: zod.”, “O projeto passou a usar 3 bibliotecas: a, b e c.”, até cinco nomes e “e mais N”. Sem nomes: “A configuração do projeto mudou.”
- `landsInCode`: nenhum documento e ao menos um alvo.
- `useDevServer` passa a ser chamado em `App`, com `CodeWorkspace` recebendo `devServer` por prop. Hoje ele depende de remontagem por projeto: recarregar preferência, alvo, confirmação e snapshot quando `storageKey` mudar, e descartar respostas do projeto anterior.
- A detecção roda ao abrir o projeto, em qualquer área. A busca periódica do Vite continua só com **Code** visível.

- [ ] **Passo 1:** escrever em `tests/runProject.test.mjs` uma tabela com cada fase, os casos de `needsApproval` da tarefa 6, singular e plural de `installSummary`, o limite de nomes e `landsInCode`. `pnpm test` deve falhar.
- [ ] **Passo 2:** acrescentar em `dev-server.spec.mjs` o teste `switching projects reloads the remembered server without leaking the previous one`.
- [ ] **Passo 3:** implementar e mover o controlador.
- [ ] **Passo 4:** rodar `pnpm test` e `pnpm test:studio`. Os testes atuais de servidor devem passar sem alteração, inclusive o que exige que o controle de **Code** não abra o Chrome.

Mensagem: `refactor(dev-server): share one controller across Canvas and Code`

---

### Tarefa 10: botão Rodar projeto

**Arquivos:** criar `src/agent/useRunProject.ts`, `src/shell/RunProject.tsx` e `tests/studio/run-project.spec.mjs`. Alterar `TopBar.tsx`, `App.tsx`, `CodeBrowser.tsx`, `CodeWorkspace.tsx` e `DevServerControl.tsx`.

**Consome:** `runProject`, `projectEnvironment`, `runPhase`, `needsApproval` e `installSummary`.

**Produz:**

```ts
export interface OpenRequest { id: number; url: string; isolated: boolean }
export interface RunController {
  phase: RunPhase; error: string; environment: EnvironmentReport | null;
  openRequest: OpenRequest | null; opened: (id: number) => void;
  run: (options?: { forceInstall?: boolean }) => void; view: () => void; cancel: () => void; showDetails: () => void;
}
```

Sequência de `run`: verificar o ambiente, pedir confirmação se necessário, chamar `runProject`, aguardar `running` com URL e emitir um `OpenRequest`. Se o agente de **Code** estiver ocupado e for preciso instalar, guardar o pedido e continuar quando ele terminar. Trocar de projeto ou cancelar descarta o pedido.

- `isolated` é verdadeiro quando `code.session.connected` ou `code.busy`.
- `CodeBrowser` consome cada `OpenRequest` uma vez e chama `opened`, porque ele remonta ao trocar perfil ou configuração. Com aba aberta, navega nela, exceto se ela já estiver na origem do app.
- **Sessão já ligada a outra aba** (`session.devtoolsAttached` sem aba na tela): `open_code_browser` desconecta o agente mesmo com `share: false`, porque o Chrome que ele usava é substituído. Nesse caso, não abrir. Preencher o endereço e mostrar “O agente está conectado a outra aba. Abrir aqui encerra essa sessão.”, com **Abrir no Navegador** como escolha explícita, disponível quando o agente terminar.
- **Falha ao iniciar:** com `suggest_install`, a ação principal é **Instalar e tentar novamente**, que chama `run({ forceInstall: true })`. Se `node.required` existir, acrescentar “O projeto pede Node.js X. Versão em uso: Y.”
- Rótulos: **Rodar projeto**, **Atualizar e rodar**, “Aguardando o agente…”, “Instalando dependências…”, “Iniciando o app…”, **Ver app** e **Tentar novamente**. O menu ao lado traz **Reiniciar**, **Parar**, **Cancelar** e **Ver detalhes**, conforme a fase.
- **Ver detalhes** abre **Code** com a saída atual, cujo título passa a ser “Saída do projeto” durante a instalação.
- Diálogo de repositório externo: título “Rodar este projeto?”, texto “Este projeto vai executar código neste computador. Continue se você confia na origem.”, os comandos logo abaixo e o botão **Confiar e rodar**.
- Diálogo de dependências novas: título “Atualizar o projeto?”, `installSummary` e o botão **Atualizar e rodar**.
- Ambiente incompleto: usar os textos da spec, com o link por `openUrl` do plugin `opener` e **Verificar novamente**. O plugin só pode ser importado em `src/lib/tauri.ts`. Sem Chrome, o app continua rodando e o diálogo oferece **Copiar endereço**.

- [ ] **Passo 1:** escrever em `run-project.spec.mjs` os testes que devem falhar:
  1. projeto criado roda do Canvas sem diálogo e termina em **Code → Navegador** com uma abertura;
  2. repositório externo mostra um diálogo; cancelar não chama `run_project`;
  3. dependência nova mostra “O projeto passou a usar 1 biblioteca: zod.”;
  4. sessão de **Code** conectada, parada ou em execução: abre com `share: false`, sem desconectar; ligada a outra aba: não abre sozinha e explica;
  5. agente ocupado: aguarda e roda uma vez quando ele termina;
  6. clique duplo gera uma chamada;
  7. trocar de projeto durante a instalação não abre o navegador;
  8. cancelar durante a instalação volta a **Rodar projeto**;
  9. falha de rede mostra a mensagem e permite repetir; falha ao iniciar com `suggestInstall` oferece instalar, envia `forceInstall: true` e mostra a versão pedida do Node.js;
  10. Node.js ausente, Node.js antigo e Chrome ausente mostram as ações da spec;
  11. sem servidor detectado, o botão não aparece;
  12. Vite externo abre a escolha atual;
  13. na menor largura coberta pela configuração do Playwright, o botão fica inteiro na tela.
- [ ] **Passo 2:** `pnpm test:studio` deve falhar só nos testes novos.
- [ ] **Passo 3:** implementar, com `dialog` nativo, foco devolvido ao botão e mudanças de fase anunciadas em `role="status"`.
- [ ] **Passo 4:** rodar `pnpm build`, `pnpm test` e `pnpm test:studio`. Devem passar.

Mensagem: `feat(shell): run and view the project from the top bar`

---

### Tarefa 11: criação, abertura e troca de Design System

**Arquivos:** alterar `ProjectHome.tsx`, `App.tsx`, `CodeBrowser.tsx`, `AgentPanel.tsx`, `lib.rs`, `src/lib/tauri.ts`, `tests/studio/{run-project.spec,navigation.spec,tauri}.mjs`.

**Consome:** `installDependencies`, `landsInCode` e `unresolved_imports`.

**Produz:** o comando `unresolved_profile_imports(profile_id: String) -> Vec<String>`, em `tauri.ts` como `unresolvedProfileImports(profileId)`. Retorna lista vazia quando o projeto não foi criado pelo Figmify.

- **Formulário:** sob o botão, “O Figmify cria um app React e instala as dependências. A instalação usa a internet.” **Ver detalhes** lista React, Vite, TypeScript, npm e as pastas principais.
- **Após criar:** abre no Canvas e chama `installDependencies` uma vez. Ambiente incompleto ou falha não interrompe a edição; o botão mostra **Tentar novamente**.
- **Após abrir:** com `landsInCode`, vai para **Code → Navegador**. Caso contrário, Canvas.
- **Sem app:** o **Navegador** mostra “Esta pasta não tem um app web. Crie um projeto novo ou abra uma pasta com package.json.”
- **Durante a instalação:** o envio em **Code** fica desabilitado com “Aguarde a instalação das dependências.” O Canvas continua livre.
- **Trocar de perfil:** se houver imports ausentes, confirmar com o título “Trocar o Design System?” e o texto “O app foi criado com outra base. N componentes de X não existem neste projeto, e nada será convertido.” Os botões são **Trocar mesmo assim** e **Cancelar**. A regra vale para a barra superior e para o gerenciador, pois ambos usam `handleSelectDesignSystem`.
- **Ver detalhes:** quando o próprio perfil ativo cita imports ausentes, a saída do projeto os lista.

- [ ] **Passo 1:** escrever os testes que devem falhar: texto do formulário; uma instalação após criar e nenhuma abertura do navegador; criação concluída mesmo com falha de rede; repositório sem `.fig` abre em **Code**; repositório com `.fig` abre no Canvas; pasta sem app mostra a orientação; envio bloqueado só em **Code**; troca de perfil com cancelar, confirmar e sem aviso quando nada falta.
- [ ] **Passo 2:** ajustar em `navigation.spec.mjs` somente os casos em que o novo comportamento está na spec. O teste “opens an empty project on Canvas” continua válido, pois não há servidor detectado.
- [ ] **Passo 3:** implementar.
- [ ] **Passo 4:** rodar `pnpm check:harness`, `pnpm build`, `pnpm test`, `pnpm test:studio` e `pnpm test:rust`. Devem passar.

Mensagem: `feat(projects): prepare new apps and open web repositories in Code`

---

### Tarefa 12: documentação e verificação no app

**Arquivos:** `README.md`, `docs/{README,product-decisions,guia-de-uso,code-e-agente,testes-e-qualidade}.md` e os `AGENTS.md` da raiz, de `src-tauri/`, `workspace/`, `dev_server/`, `storybook/`, `src/`, `src/agent/`, `src/projects/` e `tests/`.

- [ ] **Passo 1:** em `product-decisions.md`, registrar os dois contratos aprovados: projetos criados nascem confiáveis até scripts, dependências ou configuração mudarem; **Rodar projeto** abre o app e preserva a sessão conectada. Acrescentar o modelo embutido, a base dos mocks e a exclusão entre instalação e agente.
- [ ] **Passo 2:** no README e no `package.json`, apresentar o Figmify como ferramenta para criar e modificar projetos web, com `.fig` e agente como meios. Atualizar os guias e incluir `pnpm test:template` na tabela de validação do `AGENTS.md`, dizendo que fica fora de `test:ci`.
- [ ] **Passo 3:** rodar o conjunto final. Os dois primeiros disputam CPU e portas, então não rodam juntos.
  - `pnpm test:ci`
  - `pnpm test:template`
  - `pnpm test:browser` e `pnpm test:fast-refresh`
  - `pnpm lint:semgrep`
- [ ] **Passo 4:** conferir em `pnpm tauri:dev`, marcando o que não foi possível testar:
  1. criar “Portal da Ação” com cada perfil incluído, rodar e ver o app;
  2. fechar o Figmify durante a instalação, reabrir e rodar;
  3. abrir um repositório npm e um pnpm clonados;
  4. criar sem internet e tentar de novo com ela;
  5. rodar com uma conversa de **Code** conectada e confirmar que ela continua;
  6. abrir a prévia de **Componentes** e **Analisar todos** com os mocks;
  7. sair do app e confirmar que nenhum processo iniciado por ele restou.
- [ ] **Passo 5:** mudar a situação da spec para “implementada” e registrar o que ficou pendente.

Mensagem: `docs: describe creating and running web projects`

## Cobertura da spec

| Seção | Tarefas |
| --- | --- |
| Criar | 2, 6, 11 |
| Rodar | 8, 9, 10 |
| Quando instalar | 5, 6 |
| Página inicial e base dos mocks | 1, 2, 3 |
| Abrir um projeto existente | 9, 11 |
| Verificação do ambiente | 7, 10 |
| Projeto gerado e Design Systems | 2, 4, 11 |
| Confiança e segurança | 6, 8, 10 |
| Verificação e critérios de aceite | 2 a 4, 12 |
