# Componentes React dentro do Code Connect

## Objetivo

Remover a sub-aba **Componentes** de **Code → Componentes**. O Code Connect passa a concentrar toda a experiência de componentes, sem perder funções. As sub-abas restantes ficam na ordem **Registries → Templates → Skills e MCPs**.

## Abordagens consideradas

- **Visão própria dentro do Code Connect (escolhida):** uma chave "Vínculos Figma / Componentes React" no topo da barra lateral. Cada visão mantém a sua lista e os seus filtros.
- **Lista única com Figma e React:** descartada. Cada linha teria dois significados e os filtros "Conectados" e "Pendentes" ficariam confusos.

## Decisões

1. **Componentes React** (`ComponentExplorer`) recebe a lista agrupada (Design System / projeto), a busca, o contador `×N`, as props, a prévia simulada e a real com inspetor, a saída do Vite, "Usar em Code", "Adicionar ao template", "Abrir código" e "Copiar JSX".
2. **Prévia simulada** só aparece em Componentes React e Templates, sempre rotulada. Nunca entra na comparação com o Figma nem nas medidas.
3. **Vincular ao Figma:** com uma camada pendente aberta, o componente preenche esse vínculo. Caso contrário, começa um vínculo novo. Alterações não salvas só são descartadas com confirmação.
4. **Ida e volta:** a lista React marca quem já tem vínculo e abre cada vínculo; o vínculo tem "Ver componente".
5. **Adicionar ao template** não sai da tela. Avisa, e Code → Componentes passa a abrir em Templates. Nome e itens do template sobrevivem à navegação.
6. **Entradas para vínculos** (inspetor, chat, contador da barra de Code) abrem sempre em Vínculos Figma.
7. **Montagem:** a comparação continua montada quando a visão React está aberta, para preservar rota e tema do app. O explorador só monta quando visível.
8. Perfis sem shadcn não têm Registries e abrem em Templates.

## Fora do escopo

Backend, MCP `list_components`, formato do `figmify.connect.json` e o nome da aba **Componentes**.

## Tarefas

1. Testes em `tests/studio/`: ordem das sub-abas, explorador dentro do Code Connect, vínculo a partir do componente, rascunho preservado e retorno a Vínculos Figma.
2. `ComponentExplorer` extraído de `ComponentCatalogView`; Code Connect com as duas visões.
3. `ComponentCatalogView` reduzido e estado compartilhado no `App`.
4. Documentação, `AGENTS.md` e validação (`pnpm test`, `pnpm build`, `pnpm test:studio`, `pnpm check:harness`).
