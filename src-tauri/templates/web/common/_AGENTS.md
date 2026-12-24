# AGENTS.md

App web em React, TypeScript e Vite. Os pacotes são gerenciados com npm.

## Onde fica cada coisa

- **Componentes do Design System:** `src/components/ui/`. Procure ali, e nas dependências do `package.json`, antes de criar um novo.
- **Componentes do app:** `src/components/`.
- **Tokens:** `src/styles/theme.css`, em variáveis CSS. Use as variáveis em vez de repetir cores e medidas.
- **Contrato da API:** `api/openapi.yaml`.
- **Respostas de exemplo:** `src/mocks/handlers.ts`, usadas no lugar da API durante o desenvolvimento.

O alias `@/` aponta para `src/`.

## Dados

1. Antes de criar uma rota, procure em `api/openapi.yaml`. Se duas telas usam o mesmo dado, reaproveite o contrato existente.
2. Ao criar ou mudar uma rota, atualize o contrato e a resposta de exemplo juntos.
3. Use somente dados fictícios nos exemplos.
4. Chame a API com o endereço completo, como em `src/lib/exampleItems.ts`: `` `${window.origin}/api/exemplo` ``. Um endereço relativo falha quando o componente é aberto sozinho em uma prévia.

## Antes de concluir

Rode `npm run build`, que verifica os tipos e gera o app.
