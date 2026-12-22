# src-tauri/src/design_systems — Perfis Multi-Design System em 3 Camadas

Gerencia perfis de Design System (embutidos e locais), persistência em `.figmify/design-systems.json` e detecção/importação de registries shadcn.

## Mapa do módulo

- [mod.rs](mod.rs) — modelagem em 3 camadas, perfis incluídos (`Acme Design System`, `Material Design 3`, `Cupertino UI`, `shadcn/ui`), persistência, migração e contexto ACP.
- [registry.rs](registry.rs) — detecção de `components.json` e importação de `registry.json` (incluindo registries privados).

## Invariantes críticos

- **Separação em 3 camadas:** preserve a distinção explícita entre:
  1. **Design System (Marca/Visual):** nome, `brand_color`, `reference_tokens`, catálogo e regras.
  2. **Arquitetura/Spec (`spec`):** `proprietary-ds`, `material-design`, `shadcn-registry`, `npm-package`, `local-custom`.
  3. **Primitivos Headless (`primitives`):** `proprietary`, `material-ui`, `radix-ui`, `base-ui`, `react-aria`, `native`.
- **Prioridade e migração de configuração:** `.figmify/design-systems.json` tem prioridade sobre o legado `figmify.connect.json`. O catálogo demo Banco Laranja foi removido (projetos antigos migram para Acme com backup `.figmify/design-systems-backup-<id>.json` no primeiro salvamento); não reintroduza o perfil demo removido.
- **Escrita segura no repositório:** leitura e escrita em `.figmify/design-systems.json` devem passar pelas funções com escopo de `crate::acp::files` (sem travessia nem symlinks), e falhas de gravação não podem deixar o `WorkspaceState` em memória divergente do disco (`commit_design_systems`).
- **Sem efeitos colaterais de instalação:** cadastrar um componente ou perfil de pacote npm nunca instala nem executa pacotes no repositório.
- **Ortogonalidade com Variable Modes:** `active_design_system_id` não substitui os Variable Modes de aparência do Canvas (`editor/modes.rs`).

## Validação

```bash
pnpm test:rust
```
