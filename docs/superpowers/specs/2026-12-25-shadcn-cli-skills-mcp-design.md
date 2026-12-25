# CLI, skills e MCPs do shadcn por Design System

- **Data:** 25/12/2026
- **Situação:** implementado na branch `feat/shadcn-cli-skills-mcp`
- **Documentação de referência:** [registry](https://ui.shadcn.com/docs/registry/getting-started), [CLI](https://ui.shadcn.com/docs/cli), [skills](https://ui.shadcn.com/docs/skills) e [MCP](https://ui.shadcn.com/docs/registry/mcp)

## O que foi verificado

A CLI foi medida na versão `4.24.1`, fora do Claude Code e em projetos criados pelo Figmify.

| Item | Situação encontrada |
| --- | --- |
| Registry | O Figmify consome registries, mas a página pedida trata de **criar e publicar** um. Um `registry.json` com `include` virava um componente inexistente no catálogo, `new-york` aparecia sem a base (`radix`) e `http://localhost`, usado no guia, era recusado. |
| Aba **Inspect** | Repete medidas que **Design** já mostra. O cartão do **Code Connect** só existia ali e mostrava termos internos, como `unresolved_external`. |
| Skills | O Figmify só detectava a skill do shadcn. A instalação era um rascunho para o chat, e nenhum outro Design System tinha skills. |
| MCP | Só o servidor do shadcn, preso ao código. O Material UI também publica um servidor e skills oficiais. |
| CLI | Nenhum comando era executado pelo app. Busca, instalação e inicialização eram textos para o agente. |

Comportamentos da CLI que o desenho precisa respeitar:

- `add --yes` ainda pergunta antes de substituir um arquivo. Sem resposta, ela para no meio, já com dependências instaladas, e **termina com código 0**.
- `init` em uma pasta sem `package.json` abre a criação de um projeto novo.
- `init` sem `--base` usa Base UI, e não Radix.
- `init` e `add` gravam dependências com `^`, e o conteúdo dos registries muda com o tempo. Fixar a versão da CLI torna o **processo** repetível, não o resultado byte a byte.

## Decisões

### 1. Um executor da CLI

`design_systems/shadcn_cli.rs` executa `npx --yes shadcn@4.24.1` com argumentos fixos. A interface envia nomes de itens, nunca comandos. O `npx` roda em uma pasta temporária, com `--cwd` apontando para o projeto, para que um `.npmrc` do repositório não troque o programa executado.

| Ação | Comando | Confere depois |
| --- | --- | --- |
| Buscar | `search <origem> --query=<texto> --json` | — |
| Revisar | `add <itens> --dry-run --yes` | — |
| Instalar | `add <itens> --yes`, com `--overwrite` só se a pessoa escolher | a revisão não mudou, e todo arquivo e pacote previsto existe |
| Inicializar | `init --yes --base <base do perfil> --preset nova --no-monorepo` | `components.json` existe |
| Gerar registry | `build --output ./public/r` | `public/r/registry.json` existe |

Sem `--overwrite`, o executor responde "não" às perguntas, e os arquivos existentes ficam como estão. Instalar, inicializar e gerar ocupam o turno e a trava de `node_modules`, então nunca rodam junto com o agente ou com outra instalação. Se a instalação do projeto já estava aprovada, a nova revisão do `package.json` herda a aprovação, desde que nenhuma outra configuração de instalação tenha mudado e o item não traga um manifesto ou arquivo de travamento. Sem aprovação, instalar pacotes ou inicializar exige uma confirmação que vale só para a ação.

### 2. Projeto novo continua com o modelo embutido

O app continua sendo gravado pelo Figmify, sem rede e com versões exatas, como em [Criar e rodar projeto](2026-12-24-criar-e-rodar-projeto-design.md). Rodar `init` na criação traria versões abertas, uma fonte e uma paleta que não são do perfil. O app shadcn passa a nascer **pronto para a CLI**: `components.json` completo e o script `npm run shadcn -- <comando>`, com a mesma versão, para a pessoa e para o agente.

`init` fica para repositórios que ainda não têm `components.json`.

### 3. Skills e MCPs por Design System

O catálogo fica no código (`design_systems/toolkit.rs`), com versão ou commit fixos. O perfil guarda somente identificadores: `.figmify/design-systems.json` vem do repositório e não pode definir comandos, argumentos nem endereços.

| Design System | Skills | MCPs |
| --- | --- | --- |
| shadcn/ui e perfis `shadcn-registry` | `shadcn` | `shadcn` |
| Material Design 3 | `material-ui-styling`, `material-ui-theming` | `mui-mcp` |
| Cupertino UI | as do shadcn, só com `components.json` | as do shadcn, só com `components.json` |
| Acme e demais | nenhuma | nenhum |

Em **Skills e MCPs**, a pessoa pode mudar o conjunto do perfil ativo. Sem escolha explícita, vale o padrão da arquitetura.

- **Skills** são instaladas no projeto (`.agents/skills` e `.claude/skills`) depois de uma confirmação, com `skills@1.12.2` em uma pasta temporária. O Figmify calcula o hash dos arquivos, compara com o do catálogo e copia o resultado, sem substituir nada. A confirmação avisa que a skill do shadcn libera `npx shadcn@latest` sem perguntar no Claude Code e que o instalador exibe alertas de auditoria para ela.
- **MCPs** seguem com autorização por sessão, para a versão exata. O agente recebe a orientação de usar somente a documentação do MCP do Material UI: `generateReactCode` envia o pedido, e pode enviar o desenho, para um serviço externo.

### 4. Aba Inspect

A aba sai. O cartão do **Code Connect**, com vínculo ou sem ele, vai para **Design**, abaixo da identidade da camada. A cópia de medidas e o trecho de código por camada deixam de existir.

### 5. Registry próprio

Com um `registry.json` na raiz, **Registries** mostra nome, itens e problemas (incluindo `include`) e oferece **Gerar arquivos**. Sem ele, há um pedido pronto para o agente criar um.

## Fora do escopo

- Rodar `init` ou `add` automaticamente na criação do projeto.
- Registries autenticados pela interface. Continuam em `components.json`, com variáveis de ambiente.
- Remover skills ao trocar o Design System. O pedido ao agente cita só as do perfil ativo.
