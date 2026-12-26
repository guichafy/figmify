# src-tauri/src/workspace — Projetos, Templates e Arquivos do Repositório

Gerencia o estado agregado do workspace aberto (documentos `.fig`, biblioteca `.ds.fig`, repositório alvo, Design Systems, catálogo de componentes e configuração ACP), os templates pessoais e o leitor somente leitura do repositório.

## Mapa do módulo

- [baseline.rs](baseline.rs) — marco explícito por frame e comparação estrutural de design.
- [mod.rs](mod.rs) — `WorkspaceState`, `WorkspaceSnapshot`, troca de repositório, snapshot MCP somente leitura e estado de histórico/modos. Mantém na memória as referências de tema pendentes por perfil e, quando não há repositório, as cópias e favoritos da sessão.
- [sync.rs](sync.rs) — respostas dos comandos com apenas o que mudou (`to_update`), numeradas por revisão.
- [project.rs](project.rs) — abertura e criação de projetos (pasta de repositório com `.fig` na raiz e `.ds.fig` como biblioteca). A criação também grava o app de `web_app/` e avisa a interface em cada etapa (`Step`).
- [origin.rs](origin.rs) — valida e escreve no `README.md` do projeto o crédito do template (endereço, autor e licença informados pela pessoa).
- [design_start.rs](design_start.rs) — primeiros passos do app de um design importado: páginas para as telas e cores do design (`plan_design_start`, `apply_design_start`). Compara o que `render` escreveu com o que passaria a escrever, recusa se um desses arquivos mudou no projeto e desfaz tudo em caso de erro.
- [fig_preview.rs](fig_preview.rs) — miniatura e tamanho de um `.fig` antes de importar (`preview_fig_file`). Lê só o índice do ZIP e `thumbnail.png`; nunca abra `canvas.fig` ali.
- [web_app/mod.rs](web_app/mod.rs) — escolhe a base do app (`stack_for`) e monta os arquivos de [templates/web/](../../templates/web) em camadas, em que a última substitui as anteriores. [web_app/theme.rs](web_app/theme.rs), [web_app/scheme.rs](web_app/scheme.rs) e [web_app/color.rs](web_app/color.rs) escolhem as cores, calculam contraste e validam o que vem do perfil.
- [web_app/pages.rs](web_app/pages.rs) — endereços, arquivos e `src/routes.ts` a partir dos nomes das telas, com a camada `templates/web/screens`. O nome de uma tela é dado do arquivo: escreva-o sempre como string JSON.
- [web_app/design_colors.rs](web_app/design_colors.rs) — perfil do projeto com as cores do design. O fundo das telas vence o nome de uma variável, e as cores do perfil saem quando o modo muda.
- [web_app/imports.rs](web_app/imports.rs) — confere, sem executar nada, quais importações de um perfil não existem no projeto. Os caminhos vêm de perfis editáveis: o que não puder ser conferido conta como ausente. É a única verificação usada ao trocar o Design System.
- [web_app/export.rs](web_app/export.rs) — completa o CSS exportado em Tokens com o que o app criado precisa (marca e cores legíveis), porque a exportação substitui `src/styles/theme.css` por inteiro. Só acrescenta conteúdo ao que já seria gravado e nunca altera outros arquivos. A marca vem do token vinculado a `--brand`, depois do `--brand` que já está no arquivo e, por fim, de `src/project.ts`. A interface e o MCP recebem o mesmo CSS por `WorkspaceState::design_tokens`, que exporta só os tokens em uso, vinculados ou do perfil; `design_tokens_with(true)` leva todos.
- [library.rs](library.rs) — biblioteca local de templates pessoais e isolamento de cópias.
- [template_studio.rs](template_studio.rs) — comandos Tauri do construtor de templates (`list_templates`, `prepare_template`, `save_template`, etc.) com sessão ACP e workspace separados.
- [iteration/mod.rs](iteration/mod.rs), [iteration/snapshot.rs](iteration/snapshot.rs) e [iteration/experiment.rs](iteration/experiment.rs) — pontos de restauração de Code e worktrees privados. Use caminhos de `acp/files.rs`, confira a revisão antes de aplicar e mantenha comandos Git fora da pasta de origem.
- [repository_files.rs](repository_files.rs) — leitor preguiçoso da árvore do repositório (`list_repository_directory`, `read_repository_file`) e `implementation_digest` usado pelo salvamento automático de prévia em Code.
- [template_audit.rs](template_audit.rs) — percurso opcional que mede a importação de um `.fig` da Community com `pnpm audit:template`. Só existe nos testes com `integration-inputs`.

## Invariantes críticos

- **Staging isolado ao trocar projeto (`project.rs`):** prepare o próximo `WorkspaceState` isoladamente antes de substituir o atual, para que uma falha de abertura deixe o editor intacto.
- **Criação sem sobrescrita (`project.rs`):** todo arquivo novo passa por `Created`, que falha se o arquivo já existir e, em caso de erro, remove só o que gravou. Não use `write_atomic` ali, pois ele substitui o destino.
- **Modelo do app (`templates/web/`):** use versões exatas e um `package-lock.json` com os binários opcionais de todas as plataformas. `_gitignore` e `_AGENTS.md` têm outro nome porque o Git e os agentes aplicariam os originais a este repositório. Todo import do catálogo e do Code Connect de um perfil incluído precisa existir no app. As camadas são `common`, `shared/tailwind`, `shared/shadcn` e a da base (`stacks/shadcn` em Radix, `stacks/shadcn-base` em Base UI). `screens` entra por último, só com páginas, e serve às três bases: use nela apenas classes que existem em todas. Os dois apps têm os mesmos 20 componentes. Compartilhe os arquivos independentes de primitivas e mantenha na pasta de cada base os componentes específicos, o `components.json` e os pacotes. Nos dois perfis incluídos, preserve a biblioteca `Biblioteca.ds.fig` dos projetos em branco e dos modelos incluídos. Os dois `button` precisam aceitar as variantes, os tamanhos e o `buttonVariants` que os itens do `@shadcn` usam, porque a instalação mantém o arquivo do app por padrão. Ao mudar `stack_for` ou `primitives`, mude também `appDetails` em `src/lib/projects.ts`.
- **Respostas incrementais (`sync.rs`):** comandos devolvem `ws.to_update()`; só `get_workspace_state` devolve tudo (`to_full_update`). O frontend aplica a diferença em `src/lib/workspaceSync.ts` — mude os dois juntos. Imagens nunca vão na resposta: a janela as pede pelo protocolo `figmify-image` (`src-tauri/src/image_protocol.rs`). Da biblioteca interna seguem apenas os conjuntos em uso.
- **Templates como snapshots independentes (`library.rs`, `template_studio.rs`):** cada template pessoal guarda cópia própria do `.fig` e do perfil de Design System; nunca mantenha referência ao arquivo original, a uma sessão do editor nem à configuração de agente do projeto. O construtor usa sessão ACP, canal de eventos e workspace separados — só entra na biblioteca após salvamento explícito, e em modo `Bypass` a geração em pasta temporária deve voltar para `Manual`.
- **Limites do leitor de repositório (`repository_files.rs`):** todo acesso passa por `crate::acp::files::scoped_entry` (rejeita links simbólicos e travessia), aceita apenas texto UTF-8 até 1 MiB e 20.000 linhas, exibe até 1.000 entradas por pasta e omite ocultos, symlinks e pastas de dependências/build.
- **Limites do digest (`implementation_digest`):** ignora ocultos (`.figmify`), symlinks, `node_modules`, `dist`, `build`, `coverage`, e aborta com erro claro acima de 50.000 entradas ou 256 MiB para não travar o fim do turno.
- **Preservação de documentos ao trocar repositório:** trocar apenas a pasta do repositório recarrega o catálogo e os perfis/vínculos do novo repo, mas mantém os arquivos `.fig` abertos no workspace.

## Validação e skill

Use a skill [`web-app-template-change`](../../../.agents/skills/web-app-template-change/SKILL.md) ao alterar `web_app/` ou `templates/web/`.

```bash
pnpm test:rust
pnpm test:studio
pnpm test:template # ao mexer em web_app/ ou templates/web/
```
