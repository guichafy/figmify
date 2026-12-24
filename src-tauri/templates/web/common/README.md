# {{name}}

App web em React, TypeScript e Vite.

## Rodar

Requer Node.js 22.12 ou mais recente.

```bash
npm install
npm run dev
```

O terminal mostra o endereço do app. Para gerar a versão de produção em `dist/`, use `npm run build`. Para conferi-la, use `npm run preview`.

## Onde fica cada coisa

| Caminho | Conteúdo |
| --- | --- |
| `src/App.tsx` | Página inicial, feita para ser substituída |
| `src/components/` | Componentes do app. Os do Design System ficam em `ui/` |
| `src/styles/theme.css` | Cores e medidas do Design System |
| `api/openapi.yaml` | Contrato da API |
| `src/mocks/` | Respostas de exemplo usadas durante o desenvolvimento |
| `Telas.fig` | Telas do projeto |

As convenções do código estão em [AGENTS.md](AGENTS.md).
