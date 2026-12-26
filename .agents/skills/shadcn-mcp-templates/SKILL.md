---
name: shadcn-mcp-templates
description: >-
  Guia para usar o servidor MCP do shadcn (get_project_registries,
  search_items_in_registries, view_items_in_registries,
  get_item_examples_from_registries, get_audit_checklist) ao auditar ou
  atualizar os templates shadcn/ui (Radix e Base UI) ou validar compatibilidade
  de registries no Figmify.
---

# Usar o MCP do shadcn nos templates e registries do Figmify

Define **quando usar** e **quando NÃO usar** o servidor MCP `shadcn` neste repositório, evitando modificações indevidas na UI desktop do estúdio.

## Fronteira obrigatória (leia antes de chamar qualquer ferramenta)

- **NÃO instale componentes shadcn na raiz do Figmify (`src/`):** a interface desktop do Figmify usa estilização própria com tokens em [src/index.css](../../../src/index.css) e não tem `components.json` na raiz. Nunca rode `shadcn add` contra a raiz do repositório.
- **USE o MCP `shadcn` para:**
  1. Auditar e manter alinhados os 20 componentes de [src-tauri/templates/web/stacks/shadcn/](../../../src-tauri/templates/web/stacks/shadcn/components.json) (Radix `new-york`) e [src-tauri/templates/web/stacks/shadcn-base/](../../../src-tauri/templates/web/stacks/shadcn-base/components.json) (Base UI `base-vega`) + `shared/shadcn/`.
  2. Inspecionar estrutura, dependências, `buttonVariants`, variantes e arquivos reais de itens oficiais (`@shadcn`) ou comunitários (`@cupertinoui` etc.) ao evoluir [shadcn.rs](../../../src-tauri/src/design_systems/shadcn.rs), [shadcn_cli.rs](../../../src-tauri/src/design_systems/shadcn_cli.rs), [shadcn_match.rs](../../../src-tauri/src/code_connect/shadcn_match.rs) ou [shadcn_kit/](../../../src-tauri/src/figma/shadcn_kit/mod.rs).
  3. Rodar o checklist de qualidade após atualizar componentes de template (`get_audit_checklist`).

## Fluxo recomendado com o MCP `shadcn`

1. **Consultar sem alterar o disco:**
   - Use `search_items_in_registries` / `list_items_in_registries` para localizar o item de referência (`@shadcn/button`, `@shadcn/select`, etc.).
   - Use `view_items_in_registries` para inspecionar o código-fonte, dependências npm (`radix-ui` vs `@base-ui/react`, `lucide-react`, `tw-animate-css`) e arquivos afetados.
   - Use `get_item_examples_from_registries` para validar props, composições e slots esperados pelos exemplos oficiais.

2. **Aplicar manualmente nas camadas corretas de `src-tauri/templates/web/`:**
   - Código independente de primitiva → `src-tauri/templates/web/shared/shadcn/src/components/ui/`.
   - Código específico Radix → `src-tauri/templates/web/stacks/shadcn/src/components/ui/`.
   - Código específico Base UI → `src-tauri/templates/web/stacks/shadcn-base/src/components/ui/`.
   - Preserve versões exatas em `package.json`, mantenha `buttonVariants` e tamanhos (`xs`, `icon-sm`) em ambas as bases e valide o resultado com `get_audit_checklist`.

3. **Validar integração completa:**
   - Siga também [`web-app-template-change`](../web-app-template-change/SKILL.md) e rode:

```bash
pnpm test:rust
pnpm test
pnpm test:template
```
