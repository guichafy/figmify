# src-tauri/src/storybook — Catálogo de componentes

Descobre os componentes React/TypeScript do repositório local e oferece uma prévia opcional via Vite.

## Mapa do módulo

- [mod.rs](mod.rs) — `ComponentCatalog`, `ScannedComponent`, scanner TSX e reconhecimento de entradas públicas de `package.json`.
- [libraries.rs](libraries.rs) — detecção estática de bibliotecas de componentes no manifesto e nos imports e reexportações de cada arquivo. Mantenha a distinção entre dependências declaradas, imports locais e sugestões de registries.
- [monitor.rs](monitor.rs) — acompanha alterações externas do repositório ativo e publica apenas o catálogo e a configuração detectada pelo evento `catalog:updated`. Cancele o monitor ao trocar de repositório ou sair.
- [preview.rs](preview.rs) e [workbench_runner.mjs](workbench_runner.mjs) — `WorkbenchPreviewManager`, detecção estática de projetos React + Vite com `index.html`, aprovação persistida por hash SHA-256 (`dev.figmify.app/workbench-preview-trust-v1.json`) e servidor Vite temporário em `127.0.0.1` que executa o app real com inspetor visual da árvore React em Shadow DOM sem alterar arquivos do repositório. Em **Analisar todos**, o inspetor pode montar exports vinculados do manifesto em documentos temporários com as props do vínculo e o tema CSS da página. Resolva os providers exclusivamente pelo manifesto autenticado e meça o componente dentro dos providers. O runner termina quando a entrada padrão dele fecha, o que cobre um Figmify encerrado à força: quem o inicia precisa manter `stdin` aberto (`runner_command`).
- [workbench_runner.mjs](workbench_runner.mjs) — em **React do projeto**, confira a identidade do export no manifesto e a revisão da amostra. `applyThemePreview` recebe o modo e valores normalizados para o documento descartável. Nunca aplique os ajustes na página do app.

## Invariantes críticos

- **Análise estática segura:** o scanner de componentes e a detecção de prévia real (`preview.rs`) leem apenas arquivos via `scoped_entry`; nunca execute código ou scripts do repositório alvo sem aprovação explícita da pessoa.
- **Prévia real isolada e sem sujeira (`preview.rs`):** o runner Node/Vite e o manifesto de componentes ficam em diretório temporário fora do repositório, nunca alteram o projeto alvo, escutam apenas em `127.0.0.1` com token de sessão, executam `node` diretamente sem shell em grupo de processos próprio e encerram ao trocar de projeto/repositório ou sair do app.
- **O que a aprovação cobre (`preview.rs`):** o hash inclui `package.json` e todos os nomes de `VITE_CONFIG_FILES`, presentes ou não, porque o Vite carrega só o primeiro da ordem dele. Se um deles não puder ser conferido (link simbólico, pasta, arquivo ilegível), `trust_fingerprint` é `None` e `approval_lasts` é falso: a prévia nunca é confiável, a confirmação vale só para aquele início, e a interface não pode prometer que vai lembrá-la. Mesmo assim, `revision` acompanha o que puder ser lido. `start_locked` confere a revisão de novo logo antes de criar o processo. Limites aceitos: mudar `dev-mocks.ts` ou a configuração do PostCSS não derruba uma aprovação existente; e a conferência é feita só ao iniciar, então uma prévia aberta recarrega uma configuração alterada sem perguntar, como faz o `npm run dev`.
- **Troca de projeto:** `stop_for_repo_change` devolve a trava `op_lock`, que precisa ser mantida até o workspace mudar. Os comandos leem o projeto aberto só depois de obtê-la.
- **Montagem isolada (`workbench_runner.mjs`):** o código injetado é montado com `.toString()`, então cada função nova entra na lista de `buildInspectorSource` ou `buildIsolatedSource` e não pode depender do escopo do módulo. O documento descartável desliga `HTMLElement.focus`, porque diálogos e menus roubariam o foco do Figmify. `composeExample` usa somente exports do próprio projeto. Um hot update não chega ao documento isolado: o watcher do Vite envia `figmify:source-changed` e o inspetor monta de novo.
- **Identidade no inspetor (`workbench_runner.mjs`):** reconheça um componente pelo registro de exports (`figmify.vite.exports`). O nome só vale para um export que ainda não foi carregado (`figmify.vite.loaded`), porque bibliotecas usam os mesmos nomes. `_debugSource` e `_debugStack` apontam o arquivo que criou o elemento, então não servem para contar instâncias.
- **Projetos criados pelo Figmify:** `approve_root_preview` aprova a prévia sem perguntar. Só `dev_server` pode chamá-la, na criação do projeto ou depois de conferir que a configuração do Vite ainda é a original.

## Validação

```bash
pnpm test:rust
pnpm test:studio
```
