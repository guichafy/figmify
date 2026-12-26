# CLAUDE.md

@AGENTS.md

As instruções acima valem integralmente para sessões do **Claude Code** neste repositório.

- Antes de alterar arquivos em um módulo, leia também o `AGENTS.md` local correspondente listado no mapa de módulos.
- Ao executar fluxos cobertos por skills (IPC Tauri, round-trip `.fig`, `EditorOp`, navegador/revisão visual ou testes E2E do Studio), consulte o `SKILL.md` correspondente em `.agents/skills/`.
- Mantenha a validação proporcional à área alterada e rode `pnpm check:harness` sempre que editar instruções, skills ou comandos IPC.

## Git

Siga o [fluxo trunk-based](AGENTS.md#fluxo-trunk-based). Crie uma branch de curta duração a partir de `origin/main` atualizado e abra um PR para a `main` protegida. Faça commit e push somente quando solicitado. Se a `main` avançar, atualize a branch da tarefa com rebase.

Com autorização para integrar, use exclusivamente **Rebase and merge**. Se a CI estiver em andamento, ative o **auto-merge** no PR. A integração exige branch atualizada, conversas resolvidas e sucesso em `checks`, `template` e `semgrep`. Confirme o estado `Merged` antes de informar a conclusão. O GitHub exclui a branch remota de origem automaticamente.
