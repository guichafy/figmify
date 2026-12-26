# CLAUDE.md

@AGENTS.md

As instruções acima valem integralmente para sessões do **Claude Code** neste repositório.

- Antes de alterar arquivos em um módulo, leia também o `AGENTS.md` local correspondente listado no mapa de módulos.
- As skills de engenharia ficam em `.agents/skills/` e são expostas nativamente em `.claude/skills/` via symlink — ative a skill correspondente ao fluxo antes de editar (IPC Tauri, `.fig`, `EditorOp`, navegador/revisão visual, `dev_server`/Rodar projeto, MCP/ACP, Design Systems/shadcn, templates web, MCP `shadcn` ou testes E2E/QA visual).
- Mantenha a validação proporcional à área alterada e rode `pnpm check:harness` sempre que editar instruções, skills, hooks ou comandos IPC/MCP.

## Git

Siga o [fluxo trunk-based](AGENTS.md#fluxo-trunk-based). Crie uma branch de curta duração a partir de `origin/main` atualizado e abra um PR para a `main` protegida. Faça commit e push somente quando solicitado. Se a `main` avançar, atualize a branch da tarefa com rebase.

Com autorização para integrar, use exclusivamente **Rebase and merge**. Se a CI estiver em andamento, ative o **auto-merge** no PR. A integração exige branch atualizada, conversas resolvidas e sucesso em `checks`, `template` e `semgrep`. Confirme o estado `Merged` antes de informar a conclusão. O GitHub exclui a branch remota de origem automaticamente.
