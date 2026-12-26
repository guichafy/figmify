# src — Frontend React 19, TypeScript e Tailwind CSS v4

Regras transversais da interface do Figmify. Leia também o `AGENTS.md` específico do módulo de domínio antes de editar.

## Organização de pastas

- [App.tsx](App.tsx) e [main.tsx](main.tsx) — estado principal da aplicação e composição das áreas.
- `src/agent/` — chat, sessões ACP, permissões, navegador e prévias de Code ([agent/AGENTS.md](agent/AGENTS.md)).
- `src/canvas/` — motores DOM/SVG e Skia/CanvasKit, exportação e índice espacial ([canvas/AGENTS.md](canvas/AGENTS.md)).
- `src/editor/` — `CanvasViewport`, inspetor, árvore de camadas, propriedades e imagens ([editor/AGENTS.md](editor/AGENTS.md)).
- `src/prototype/` — editor e reprodutor de protótipos navegáveis ([prototype/AGENTS.md](prototype/AGENTS.md)).
- `src/design-system/` — Code Connect, perfis DS, componentes e tokens ([design-system/AGENTS.md](design-system/AGENTS.md)).
- `src/projects/` — tela inicial de projetos e construtor de templates ([projects/AGENTS.md](projects/AGENTS.md)).
- `src/shell/` — casca da janela e diálogos globais ([TopBar.tsx](shell/TopBar.tsx), [RunProject.tsx](shell/RunProject.tsx), [SwitchProfile.tsx](shell/SwitchProfile.tsx), [ThemeSwitch.tsx](shell/ThemeSwitch.tsx), [SettingsDialog.tsx](shell/SettingsDialog.tsx), [ClipboardDialog.tsx](shell/ClipboardDialog.tsx), [useLanding.ts](shell/useLanding.ts)). `useProfileSwitch` pergunta antes de trocar para um Design System com componentes que o app criado não tem: toda troca passa por `handleSelectDesignSystem`, que responde se ela aconteceu, e quem a chama não pode continuar depois de uma recusa. Criar um perfil ou excluir o ativo não pergunta: `lacks` diz depois, no gerenciador, o que falta. `useLanding` leva um repositório web sem `.fig` a **Code → Navegador**, uma vez por abertura e só se a pessoa ainda não saiu do lugar, não está em um campo nem com um diálogo aberto.
- `src/lib/` — camada IPC ([tauri.ts](lib/tauri.ts)) e funções puras testadas diretamente no Node (`agentMarkdown.ts`, `codeHighlight.ts`, `community.ts`, `componentSnippet.ts`, `componentWorkbench.ts`, `connectColor.ts`, `connectMetrics.ts`, `designStart.ts`, `figImages.ts`, `figmaClipboard.ts`, `figmaGeometry.ts`, `fonts.ts`, `interactive.ts`, `linkedStyles.ts`, `previewContext.ts`, `projects.ts`, `prototype.ts`, `shadcnAssets.ts`, `shadcnTheme.ts`, `startScreen.ts`, `textLayout.ts`, `themeDraft.ts`, `themeStudio.ts`, `tokenConfig.ts`, `workspaceSync.ts`).
- `src/types/index.ts` — espelho dos tipos serializados pelo Rust (alguns tipos locais de área ficam em `src/agent/browser.ts`, `src/agent/visualReview.tsx`, etc.).

## Contratos obrigatórios

1. **IPC centralizado (enforced via Semgrep):** chame `invoke`, `listen` e `@tauri-apps/api/window` **somente** em [lib/tauri.ts](lib/tauri.ts). Mantenha paridade com `generate_handler!` em `src-tauri/src/lib.rs` (verificado por `pnpm check:harness`) e simule comandos exercitados pela UI em [tests/studio/tauri.mjs](../tests/studio/tauri.mjs).
2. **Módulos testados pelo Node (`src/lib/*.ts`, `src/agent/{browser,contextCatalog,devServer,providers,runProject,session,turn}.ts`):** `pnpm test` importa esses arquivos diretamente com `node --experimental-strip-types`. Use sempre `import type` para tipos, inclua a extensão `.ts` nos imports de valores entre módulos testados, e **evite** `enum`, `namespace` e JSX nesses arquivos.
3. **Temas vs cores do documento:** cores da interface vêm das variáveis CSS em [index.css](index.css) (com modo claro padrão e modo escuro). As cores dos documentos `.fig` são independentes do tema da interface e nunca devem usar tokens do tema do app.
4. **Idioma da UI:** todos os textos visíveis, avisos, labels e mensagens de erro devem estar em português do Brasil com acentuação correta.
5. **Proteção de trabalho não salvo:** fluxos que descartam documentos (trocar projeto, remover documento, reabrir `.fig`, fechar janela) devem consultar `unsavedDocuments` ([lib/projects.ts](lib/projects.ts)) e pedir confirmação.
6. **Chaves persistidas:** não altere chaves `figmify.*` de `localStorage` sem pedido explícito.

## Validação

```bash
pnpm build
pnpm test
pnpm test:studio
pnpm check:harness
```
