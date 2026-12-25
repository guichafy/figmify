# {{name}}

App web em React, TypeScript e Vite.

## Rodar

Requer Node.js 22.12 ou mais recente.

```bash
npm install
npm run dev
```

O terminal mostra o endereço do app. Para gerar a versão de produção em `dist/`, use `npm run build`. Para conferi-la, use `npm run preview`.

## Dados de exemplo

Durante o desenvolvimento, as chamadas `fetch` e `XMLHttpRequest` a `/api` e a outros endereços não saem do navegador: quem responde é `src/mocks/handlers.ts`. Uma chamada sem resposta definida falha e aparece no console.

Para usar uma API de verdade, copie `.env.example` para `.env.local` e troque o valor por `VITE_API_MODE=real`. A versão de produção não inclui as respostas de exemplo.

## Onde fica cada coisa

| Caminho | Conteúdo |
| --- | --- |
| `src/App.tsx` | Página inicial, feita para ser substituída |
| `src/components/` | Componentes do app. Os do Design System ficam em `ui/`, quando não vêm de um pacote |
| `src/styles/theme.css` | Cores e medidas do Design System. As cores que precisaram de ajuste para ficarem legíveis, ou que foram ignoradas, estão listadas no fim do arquivo |
| `api/openapi.yaml` | Contrato da API |
| `src/mocks/` | Respostas de exemplo usadas durante o desenvolvimento |
| `Telas.fig` | Telas do projeto |

As convenções do código estão em [AGENTS.md](AGENTS.md).
