# src/design-system — Code Connect, Perfis DS, Storybook e Tokens

Telas e diálogos responsáveis por configurar Design Systems em 3 camadas, vincular instâncias Figma a componentes reais do repositório, inspecionar Storybook/Workbench e exportar Design Tokens.

## Mapa do módulo

- [CodeConnectView.tsx](CodeConnectView.tsx) — comparação visual lado a lado e sobreposição (onion-skin) entre camada Figma e componente React/Storybook, edição de props/slots/notas e exportação de `figmify.connect.json`.
- [DesignSystemsDialog.tsx](DesignSystemsDialog.tsx) — gerenciamento de perfis multi-DS (criar do zero, clonar, editar, importar `registry.json` shadcn, cadastrar componentes npm/locais e atalho para configurar tokens do perfil com Devin ACP).
- [DesignSystemPreview.tsx](DesignSystemPreview.tsx) — renderização de prévia simulada ou indisponível de componente no Workbench, além do wrapper de Storybook.
- [LiveComponentPreview.tsx](LiveComponentPreview.tsx) — host iframe da aplicação real via Vite com inspetor visual React (`postMessage` autenticado por token de sessão, modos **Na página** / **Focar**, seletor de instâncias, picker de componentes no DOM e escala externa do viewport real).
- [StorybookView.tsx](StorybookView.tsx) e [StoryPreview.tsx](StoryPreview.tsx) — conexão com Storybook (`index.json`/`stories.json`), agrupamento **Design System** vs. **Componentes do projeto**, controle da prévia real Vite com confirmação de confiança e fallback para abrir no navegador externo quando o iframe for bloqueado.
- [TokensView.tsx](TokensView.tsx) — hub de gerenciamento de Design Tokens (extração em 3 níveis: Variables com aliases/modes → Styles locais → valores observados das camadas), detecção estática do repositório, fluxo assistido pelo Devin ACP (sugestão somente leitura com diff revisável e configuração no projeto), edição de vínculos Figma → DS, exportação W3C DTCG/CSS/Tailwind v4 `@theme` e detector de drift.

## Invariantes críticos

- **Semelhança fiel de snippets (`src/lib/componentSnippet.ts`):** a geração de imports nomeados/padrão, JSX e prioridade de props (`valor fixo > override > variante > padrão`) deve permanecer centralizada em [../lib/componentSnippet.ts](../lib/componentSnippet.ts) e validada por `tests/componentSnippet.test.mjs`.
- **Code Connect vive em Code:** mantenha o fluxo dentro da área **Code**, usando apenas componentes reais do repositório ou cadastrados no perfil ativo (sem reintroduzir catálogos de demonstração removidos como Banco Laranja).
- **Prévia segura de Storybook:** se o Storybook restringir embed em iframe, ofereça **Abrir no navegador** sem tentar contornar cabeçalhos `X-Frame-Options`/CSP.
- **Transparência no Workbench:** nunca adicione novos mocks estáticos em `DesignSystemPreview.tsx` para componentes customizados do repositório; indique explicitamente prévia real (Vite/Storybook) vs. prévia simulada vs. indisponível. Ver [docs/storybook-workbench-preview.md](../../docs/storybook-workbench-preview.md).
- **Cadastrar ≠ instalar:** diálogos de criação de perfil e cadastro de componente npm nunca disparam instalações de pacote.

## Validação

```bash
pnpm test
pnpm build
pnpm test:studio
pnpm test:storybook
```
