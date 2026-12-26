# src-tauri/src/code_connect — Vínculos Locais Code Connect

Mapeia `componentKey` e nomes canônicos do Figma para componentes reais do repositório (imports, props, variantes, slots e notas de uso), sem depender do Figma Dev Mode.

## Mapa do módulo

- [grounding.rs](grounding.rs) — análise local de componentes, propriedades e ícones.
- [mod.rs](mod.rs) — `CodeConnectRegistry`, `CodeConnectEntry`, resolução de vínculos (incluindo correspondência de prefixo `/` para variantes), descoberta automática a partir do catálogo escaneado e exportação/carga de `figmify.connect.json`.
- [shadcn_match.rs](shadcn_match.rs) — normalização de nomes de kits comunitários shadcn/ui (Sitsiilia, Pietro, Obra, shadcncraft), auto-descoberta não destrutiva de entradas Code Connect e classificação de instâncias não mapeadas (`obra_custom` para prefixo `OC /` e `shadcn_registry_item` para `@shadcn/<item>`).
- [styles.rs](styles.rs) — sugestões por análise da árvore sintática TSX, trocas individuais ou em lote por variáveis CSS e reversão da última operação. Valide todos os arquivos antes de gravar. Agrupe exports por arquivo, aplique as substituições em ordem decrescente de posição e faça uma gravação atômica por TSX. Em caso de erro, restaure os arquivos já escritos apenas quando ainda contiverem os bytes esperados. As operações de escrita usam o catálogo do repositório, conferem a revisão e reservam o turno de edição.
- [metrics.rs](metrics.rs) — classificação dos tokens de tipografia, espaçamentos e raios e identificação dos lados afetados por cada valor em estilos e classes estáticas.

## Invariantes críticos

- **Nome do componente:** em um conjunto, `component_name` é a variante (`Style=Text, Icon=On`) e `set_name` é o nome que as pessoas usam (`Button`). Resolva vínculos com `component_identity` e `find_component` (no frontend, `findCodeConnectEntry`): chave, nome da variante e, por fim, o conjunto. Ícones e logos (`is_icon`) ficam fora da cobertura.
- **Mesma prioridade em toda a stack:** a resolução de propriedades de instância deve manter a ordem idêntica na IR, no servidor MCP e no frontend (`src/lib/componentSnippet.ts`): **valor fixo > override > variante > valor padrão**. Na camada de variante, um mapeamento booleano também é ligado pelo eixo `state` com o mesmo nome (`state=disabled` → `disabled`). Os padrões declarados por um conjunto de variantes ficam abaixo da variante, logo antes do padrão do vínculo.
- **Segurança de arquivo no repositório:** toda leitura e gravação de `figmify.connect.json` no repositório alvo deve respeitar as proteções de `crate::acp::files` (`scoped_entry` / `write_scoped_file`) para bloquear links simbólicos e gravações não atômicas.
- **Exportação explícita:** `figmify.connect.json` é exportação de compatibilidade do perfil ativo; a fonte primária multi-perfil do projeto continua sendo `.figmify/design-systems.json`.
- **Identificador estável:** não altere o nome `figmify.connect.json` sem pedido explícito.

## Validação

```bash
pnpm test:rust
pnpm test
```
