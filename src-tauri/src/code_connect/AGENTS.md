# src-tauri/src/code_connect — Vínculos Locais Code Connect

Mapeia `componentKey` e nomes canônicos do Figma para componentes reais do repositório (imports, props, variantes, slots, notas de uso e IDs de Storybook), sem depender do Figma Dev Mode.

## Mapa do módulo

- [mod.rs](mod.rs) — `CodeConnectRegistry`, `CodeConnectEntry`, resolução de vínculos, descoberta automática a partir do catálogo escaneado e exportação/carga de `figmify.connect.json`.

## Invariantes críticos

- **Mesma prioridade em toda a stack:** a resolução de propriedades de instância deve manter a ordem idêntica na IR, no servidor MCP e no frontend (`src/lib/componentSnippet.ts`): **valor fixo > override > variante > valor padrão**.
- **Segurança de arquivo no repositório:** toda leitura e gravação de `figmify.connect.json` no repositório alvo deve respeitar as proteções de `crate::acp::files` (`scoped_entry` / `write_scoped_file`) para bloquear links simbólicos e gravações não atômicas.
- **Exportação explícita:** `figmify.connect.json` é exportação de compatibilidade do perfil ativo; a fonte primária multi-perfil do projeto continua sendo `.figmify/design-systems.json`.
- **Identificador estável:** não altere o nome `figmify.connect.json` sem pedido explícito.

## Validação

```bash
pnpm test:rust
pnpm test
```
