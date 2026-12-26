---
name: web-app-template-change
description: >-
  Fluxo seguro para alterar os modelos embutidos de projetos web gerados pelo
  Figmify (src-tauri/templates/web/), o montador em camadas
  (src-tauri/src/workspace/web_app/), o resumo de stack em src/lib/projects.ts
  ou o script scripts/test-web-app.mjs.
---

# Alterar modelos de projetos web (`templates/web/` e `web_app/`)

Garante que todo projeto criado pelo Figmify instale, compile, passe no build de produção e rode fora do Figmify tanto em **Radix UI** quanto em **Base UI**.

## Antes de editar

Leia [src-tauri/src/workspace/AGENTS.md](../../../src-tauri/src/workspace/AGENTS.md) e [src/projects/AGENTS.md](../../../src/projects/AGENTS.md).

## Arquitetura em camadas

A criação monta as camadas nesta ordem (a última sobrescreve arquivos anteriores):

1. `src-tauri/templates/web/common/` — base comum (`index.html`, `tsconfig*.json`, `api/openapi.yaml`, `dev-mocks.ts`, `src/mocks/*`, `_gitignore`, `_AGENTS.md`, `_CLAUDE.md`).
2. `src-tauri/templates/web/shared/tailwind/` — `vite.config.ts` com Tailwind v4.
3. `src-tauri/templates/web/shared/shadcn/` — `index.html`, `src/App.tsx`, `src/lib/utils.ts` e componentes independentes de primitivas.
4. Camada da base escolhida por `stack_for`:
   - `stacks/shadcn/` — perfil `shadcn-registry` com **Radix UI** (`new-york`).
   - `stacks/shadcn-base/` — perfil `shadcn-registry` com **Base UI** (`base-vega`, `@base-ui/react`).
   - `stacks/tailwind/` — perfil `shadcn-registry` com `react-aria` (sem `components.json`, pronto para **Inicializar**).
5. `src-tauri/templates/web/screens/` — só quando o app tem uma página por tela do design (`render_with`): `src/App.tsx` com os endereços e `PendingScreen`. `web_app/pages.rs` gera `src/routes.ts` e `src/pages/*`. Vale para todas as bases, sem dependência nova e sem classes que uma delas não tem.

## Regras obrigatórias

1. **Paridade Radix ↔ Base UI:**
   - Os dois apps shadcn mantêm os mesmos 20 componentes em `templates/web/.../src/components/ui/`.
   - Compartilhe o que não depende de primitivas em `shared/shadcn/`; mantenha em `stacks/shadcn/` e `stacks/shadcn-base/` apenas componentes específicos, `components.json` e `package(-lock).json`.
   - Ambos os `button.tsx` devem exportar `buttonVariants` e aceitar as variantes e tamanhos esperados por `@shadcn` (`xs`, `icon-sm`, etc.), pois a instalação mantém arquivos existentes por padrão.
   - Todo import listado no catálogo e no Code Connect do perfil precisa existir no app gerado.

2. **Versões exatas e arquivos protegidos:**
   - Use versões exatas em `package.json` (sem `^`/`~`) e mantenha `package-lock.json` com binários opcionais de todas as plataformas.
   - Mantenha prefixo `_` em `_gitignore`, `_AGENTS.md` e `_CLAUDE.md` para que Git e agentes não os apliquem ao repositório do Figmify.
   - Nunca substitua arquivos existentes durante **Criar projeto** (`Created` em `project.rs` desfaz apenas o que criou em caso de erro).

3. **Sincronia entre Rust, frontend e tokens:**
   - Ao mudar `stack_for` ou `primitives`, atualize `appDetails` em [src/lib/projects.ts](../../../src/lib/projects.ts) e cubra em [tests/projects.test.mjs](../../../tests/projects.test.mjs).
   - Mantenha mocks de desenvolvimento apenas em página (`src/mocks/`, sem Service Worker, desligáveis com `VITE_API_MODE=real`, ausentes do build de produção).
   - Garanta que `web_app/export.rs` complete `src/styles/theme.css` com marca e cores legíveis sem alterar outros arquivos.

## Validação obrigatória

```bash
pnpm test:rust
pnpm test
pnpm build
pnpm test:studio
# Teste real de geração, npm ci, build e abertura no Chromium (requer npm e internet):
pnpm test:template
```
