# Catálogo de registries do shadcn e app em Base UI

- **Data:** 25/12/2026
- **Situação:** implementado
- **Continua:** [CLI, skills e MCPs do shadcn](2026-12-25-shadcn-cli-skills-mcp-design.md)

## Intenção

O Figmify foca no shadcn/ui e no ecossistema de registries (Radix, Base UI, Cupertino e outros). Quem usa o app escolhe os registries do projeto e vê o que cada um oferece antes de instalar.

- **Entra:** escolher e remover registries, navegar pelos itens, ver código, pacotes, base e arquivos afetados; projeto novo em Radix ou Base UI conforme o perfil.
- **Não entra:** renderizar componentes. Isso executa código de terceiros e terá um desenho próprio.
- **Seria uma falha:** executar código de um item ao navegar, trocar um arquivo do projeto sem aviso ou expor o endereço de um registry privado.

## O que foi medido

Medições com `shadcn@4.24.1`, em uma cópia do app gerado.

| Observação | Consequência |
| --- | --- |
| `search` e `view` levam cerca de 1 s com o pacote em cache | A CLI basta como fonte dos dados |
| `search` não informa dependências | A base só aparece no detalhe |
| Com origens nomeadas, a falha de uma derruba a busca; sem nomes, a CLI busca as de `components.json`, devolve `errors`, mas omite `@shadcn` | **Todos** faz duas buscas: `@shadcn` e a sem nomes |
| `errors[].message` traz o endereço da origem | A interface recebe só o nome |
| `--type` recusa tipos desconhecidos | Lista fixa de tipos |
| `@cupertinoui/dialog` substitui `ui/button.tsx` e `lib/utils.ts` | O detalhe usa a simulação da CLI para avisar |
| O app gerado é sempre Radix (`new-york`) | Falta um modelo em Base UI |

## Caminhos considerados

1. **CLI para tudo (escolhido).** Resolve estilos, prioridade de `components.json` e origens privadas. Custa cerca de 1 s por consulta.
2. **Baixar os índices no Rust.** Mais rápido, mas refaz a resolução de nomes, estilos e autenticação.
3. **Os dois.** Duas fontes para o mesmo dado, que podem divergir.

## Catálogo

- **Escolha:** fica em `registries` de `components.json`, lido pela CLI e pelo MCP do shadcn. Ao escolher do diretório, a interface envia só o nome, e o backend busca o endereço.
- **Remoção:** pede confirmação e mantém os componentes instalados. Entradas com `headers`, `params`, consulta ou variável de ambiente não são removidas pelo app, porque ele não saberia refazê-las.
- **Diretório:** ordenado por `ranking.score`, com quantidade de itens, site e aviso de indisponibilidade. É possível ver os itens antes de escolher.
- **Lista:** 50 itens por vez, com total, tipo e **Carregar mais**. Temas, estilos, fontes e exemplos ficam de fora.
- **Detalhe:** código como texto, pacotes, itens necessários e base (Radix, Base UI, React Aria ou **não declarada**), a partir das dependências e dos imports. Base diferente da do projeto é aviso, não bloqueio.
- **Arquivos:** o detalhe mostra a simulação da CLI. Um arquivo que já existe gera um aviso com a consequência de manter ou substituir.
- **Depois de instalar:** o detalhe mostra as instruções do registry (`docs`) e avisa quando a CLI cria uma folha de estilo que ninguém importa, como a do Cupertino UI.
- **Rede:** nada é consultado ao abrir a tela. Cada consulta parte de um clique.

## App em Base UI

- `stack_for` passa a seguir a arquitetura: perfil `shadcn-registry` com `base-ui` recebe o modelo Base UI; com `react-aria` continua no Tailwind simples, sem `components.json`, para usar **Inicializar**; os demais recebem Radix, como em `init`.
- O modelo usa o estilo `base-vega`, o equivalente ao New York, e `@base-ui/react` em versão exata. Só mudam `button`, `label`, `components.json` e os pacotes. O resto é compartilhado.
- `button` exporta `buttonVariants`, que blocos dos registries importam.
- Os estilos ganham as variantes que os itens `base-*` esperam (`data-horizontal`, `data-vertical`) e `tw-animate-css`, sem depender do pacote `shadcn` no app. `lucide-react` também entra no modelo, porque os itens do `@shadcn` o importam sem declarar.
- O `button` das duas bases aceita os tamanhos do `@shadcn` (`xs`, `icon-sm` e outros), pois a instalação mantém o arquivo do app por padrão.
- Um segundo perfil incluído, **shadcn/ui · Base UI** (`shadcn-base-ui`), torna a escolha direta em **Criar projeto**. O padrão continua Radix.

## Decisões minhas

O perfil incluído em Base UI, `base-vega` em vez de `base-nova`, 50 itens por página e o tratamento de `react-aria`.
