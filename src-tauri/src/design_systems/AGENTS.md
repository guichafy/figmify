# src-tauri/src/design_systems — Perfis Multi-Design System em 3 Camadas

Gerencia perfis de Design System (embutidos e locais), persistência em `.figmify/design-systems.json` e detecção/importação de registries shadcn.

## Mapa do módulo

- [mod.rs](mod.rs) — modelagem em 3 camadas, `DesignSystemTokenConfig` / `TokenMappingEntry`, perfis incluídos (`Acme Design System`, `Material Design 3`, `Cupertino UI`, `shadcn/ui`), persistência, migração e contexto ACP.
- [registry.rs](registry.rs) — detecção de `components.json` (incluindo `tailwind.css` e `cssVariables`) e importação de `registry.json` (incluindo registries privados).
- [shadcn.rs](shadcn.rs) — diretório sob demanda, cadastro explícito de namespaces em `components.json`, atualização do catálogo e contexto ACP/MCP sem endereços das origens.
- [tokens_scanner.rs](tokens_scanner.rs) — detecção estática segura de tokens no repositório (CSS `:root`/`@theme`/`.dark`, `components.json`, temas MUI e JSON DTCG) e pareamento determinístico inicial.
- [mui_modes.rs](mui_modes.rs) — indícios de modo claro e escuro nos temas MUI, lidos como texto. O que o módulo não reconhece não conta, para a detecção manter a estratégia salva.
- [token_agent.rs](token_agent.rs) — preparação de prompts especializados (`tokens_suggest` somente leitura e `tokens_configure`) para o Devin ACP e simulação determinística offline de `figmify-token-proposal`.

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
