# src/projects — Tela Inicial de Projetos e Templates Pessoais

Interface inicial do aplicativo para abrir projetos existentes, criar projetos novos (em branco, por template ou importando `.fig`) e gerenciar templates pessoais reutilizáveis.

## Mapa do módulo

- [ProjectHome.tsx](ProjectHome.tsx) e [ProjectHome.css](ProjectHome.css) — tela **Projetos**, recentes locais, seleção de origem e confirmação de documentos não salvos antes de trocar de projeto.
- [ProjectArt.tsx](ProjectArt.tsx) e [ProjectFields.tsx](ProjectFields.tsx) — miniaturas visuais, seletores de Design System, resumo do app que será criado (`AppDetails`) miniatura do `.fig` escolhido (`FigFileCard`) e prévia em Canvas (`DomSvgRenderer`).
- [CommunitySource.tsx](CommunitySource.tsx) — **Link da Community**, etapas para salvar a cópia local e crédito do template. A regra do endereço está em [../lib/community.ts](../lib/community.ts) e em `origin.rs`: mude as duas juntas. O link só abre no navegador da pessoa (`openExternalUrl`); nada ali pode consultar o Figma.
- [DesignStart.tsx](DesignStart.tsx) — etapa opcional depois de importar um `.fig`: páginas, cores e implementação em sequência. `App` pede o plano (`plan_design_start`) e abre o diálogo só quando há algo a oferecer. Pular não grava nada.
- [TemplateBuilder.tsx](TemplateBuilder.tsx) — criador de templates pessoais via agente em sessão isolada ou arquivo `.fig` local.

## Invariantes críticos

- **Lógica pura testada no Node:** ordenação de recentes, filtragem de templates por perfil de Design System e detecção de documentos não salvos (`unsavedDocuments`) vivem em [../lib/projects.ts](../lib/projects.ts) e são testadas em `tests/projects.test.mjs`. `appDetails` repete a regra de `stack_for` do Rust, e o teste compara o resultado com os templates.
- **Criar termina quando os arquivos estão gravados:** a instalação das dependências começa depois, em `useRunProject`. Uma falha dela nunca aparece como erro do formulário.
- **Proteção antes de trocar projeto:** nunca descarte alterações não salvas ao sair do editor para outro projeto sem confirmação explícita.
- **Isolamento de templates pessoais (`TemplateBuilder.tsx`):** a geração de prévia usa sessão ACP, permissões (`PermissionActions`) e workspace próprios no backend (`workspace::template_studio`); cancelar ou fechar sem clicar em **Salvar template** deve descartar o rascunho sem alterar o projeto aberto.
- **Recentes e exclusão não destrutivos:** remover um projeto da lista de recentes ou excluir um template em **Meus templates** nunca apaga pastas do projeto no disco.

## Validação

```bash
pnpm test
pnpm build
pnpm test:studio
```
