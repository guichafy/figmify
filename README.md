# <img src="src/assets/figmify.svg" width="36" height="36" align="center" alt=""> Figmify

Aplicativo desktop para criar e modificar projetos web. Comece por um design, em um arquivo `.fig` local ou em um template, rode o app com um clique e transforme as telas em código com os componentes do seu Design System e a ajuda de um agente.

<p align="center">
  <img src="docs/assets/demo.gif" alt="Demonstração do Figmify: Canvas & IR, Protótipo navegável, Code Connect, comparação visual com Devin via ACP e Design Tokens" width="100%">
  <br>
  <sub><em>Canvas &amp; IR com cobertura do Design System, reprodução de protótipo, Code Connect, comparação visual 1× em Code com Devin (ACP) e Design Tokens.</em></sub>
</p>

Construído com **Tauri v2**, **Rust**, **React 19**, **TypeScript** e **Tailwind CSS v4**. A leitura e gravação do formato binário Kiwi são 100% offline (sem API do Figma), e o aplicativo usa o identificador `dev.figmify.app`, a pasta `.figmify/` e o arquivo `figmify.connect.json`.

## Por dentro do Figmify

| Canvas & IR | Code Connect |
| :---: | :---: |
| ![Canvas & IR com cobertura do Design System e inspetor](docs/assets/canvas-ir.png)<br><sub>Edição offline de `.fig`, bibliotecas `.ds.fig`, sobreposição de componentes mapeados e inspetor com Auto Layout e Code Connect.</sub> | ![Code Connect lado a lado entre Figma e React](docs/assets/code-connect.png)<br><sub>Comparação lado a lado entre `.fig` e componentes React reais, com mapeamento de props e JSX.</sub> |

| Code, Agente ACP e Comparação 1× | Design Tokens e Drift |
| :---: | :---: |
| ![Code com Devin via ACP e comparação visual pixel a pixel](docs/assets/code-compare.png)<br><sub>Chat isolado com Devin (ACP), captura do Chrome compartilhado e diferença visual `4,8% → 0,1%`.</sub> | ![Design Tokens W3C DTCG, Tailwind v4 e detector de drift](docs/assets/tokens.png)<br><sub>Exportação em Tailwind v4 `@theme`, CSS `:root` e W3C DTCG JSON com alerta de valores sem token.</sub> |

## Principais recursos

- **Criar e rodar projetos web:** cada projeto novo já nasce com um app React + Vite + TypeScript, os tokens do Design System escolhido e respostas de exemplo para a API. **Rodar projeto** instala, inicia e mostra o app, também em repositórios Node.js existentes.
- **`.fig` offline e clipboard do Figma:** decodificador e gravador Kiwi em Rust puro (Zstd/DEFLATE/Zlib), suporte a múltiplos arquivos abertos com propagação de componentes (`.ds.fig`), recuperação local de imagens e copiar/colar bidirecional no macOS (`⌘C`/`⌘V`).
- **Canvas & IR + Protótipos:** canvas infinito 2D com redlines, réguas e inspetor (`Chat`, `Design`, `Protótipo`, `IR & Audit`), edição visual com desfazer/refazer, gravação atômica e reprodução de protótipos navegáveis com troca de variantes.
- **Multi-Design System e Tokens:** perfis em 3 camadas (marca, arquitetura/spec e primitivos headless), templates reutilizáveis, importação `shadcn` e exportação de tokens em **W3C DTCG**, CSS e Tailwind v4 `@theme` com detecção de drift.
- **Code Connect e Componentes** permitem explorar os componentes TSX do projeto e do perfil ativo e vinculá-los ao Figma, montar templates com JSX, comparar o React em execução via Vite com o Figma e aplicar tokens de cor, tipografia, espaçamento e raio dos cantos diretamente no TSX. Use **Analisar todos** para conferir os vínculos salvos, inclusive componentes fora da página com providers React configuráveis, revisar as correções por arquivo e aplicá-las em vários componentes. **Desfazer tudo** reverte o último lote. Revise os vínculos em **Code → Tokens**.
- **[Registries do shadcn/ui](docs/guia-de-uso.md#componentes-do-shadcnui):** escolha os registries do projeto, veja os itens de cada um com código, pacotes e base (Radix ou Base UI), revise e instale com a CLI oficial em versão fixa. Também é possível inicializar um projeto e gerar o seu próprio registry.
- **[Skills e MCPs por Design System](docs/guia-de-uso.md#skills-e-mcps-de-cada-design-system):** cada perfil oferece aos agentes de Code o seu conjunto, com confirmação antes de instalar ou conectar.
- **Agente ACP multi-provedor com servidor MCP próprio:** integração de primeira classe com **Devin CLI** (`devin acp`), **Claude Code** (`claude-agent-acp` ou fallback `npx` confirmado), **Codex** (`codex-acp` ou fallback `npx` confirmado) e executáveis ACP v1 **Personalizados**, mantendo sessões, histórico e permissões isolados entre **Canvas & IR** (31 ferramentas MCP, edição local e bloqueio de escrita no repositório) e **Code** (15 ferramentas de leitura e comparação visual).
- **Navegador compartilhado, Fast Refresh e comparação 1×:** aba controlada do Chrome com Chrome DevTools MCP, detecção e setup assistido de Fast Refresh (React + Vite), salvamento automático de prévias e comparação visual pixel a pixel com o Figma.

## Fluxo principal

1. **Projeto ou template:** comece em **Projetos** abrindo uma pasta existente, criando uma tela em branco, usando um template (ou **Meus templates**) ou importando um `.fig` local. Clique em **Rodar projeto** para ver o app.
2. **Design e protótipo (`Canvas & IR`):** edite o desenho manualmente ou via **Chat** (ponte MCP), ajuste propriedades/modos e teste fluxos na aba **Protótipo**.
3. **Implementação (`Code`):** clique em **Implementar** para levar a seleção, o Design System e os vínculos do **Code Connect** para a sessão isolada de código.
4. **Validação e entrega:** confira o app no **Navegador**, use **Comparar com Figma** ou **Inspecionar e corrigir** para refinar o visual e use **Salvar .fig** ou **Copiar p/ Figma** quando concluir.

> **Testar sem credenciais:** ative **Usar simulador local** em **Configurar agente** e crie um projeto com **Usar template → shadcn/ui → Checkout**.

## Como executar

### Pré-requisitos

- **Rust** estável (`cargo` e `rustc`)
- **Node.js 22.12+** e **`pnpm`** (CI usa Node.js 24)
- **Google Chrome** instalado (ou variável `CHROME_PATH` com o caminho absoluto) para o navegador integrado; o pacote `chrome-devtools-mcp` já vem incluído
- *Opcional:* um agente ACP autenticado — **Devin CLI** (`devin auth login` ou `WINDSURF_API_KEY`), **Claude Code** (`claude login` ou `ANTHROPIC_API_KEY`) ou **Codex** (`codex login` ou `CODEX_API_KEY`) — para geração real via ACP

### Comandos essenciais

```bash
# Instalar dependências e o Chromium do Playwright (primeira execução)
pnpm install --frozen-lockfile
pnpm exec playwright install --only-shell chromium

# Abrir o aplicativo desktop em desenvolvimento
pnpm tauri:dev

# Validar tipos e build do frontend
pnpm build

# Rodar a suíte completa de CI (sem Figma Desktop ou Devin)
pnpm test:ci

# Gerar o build desktop nativo
pnpm tauri:build
```

| Comando | O que executa |
| --- | --- |
| `pnpm test` / `pnpm test:agent` | Testes unitários Node.js do frontend e do cliente de conversa/preview |
| `pnpm test:studio` | Build + testes Playwright da interface com IPC Tauri simulado |
| `pnpm test:rust` / `pnpm test:figma` | Suíte Rust completa / apenas round-trip, imagens e clipboard `.fig` |
| `pnpm check:harness` | Integridade de `AGENTS.md`, skills e paridade de comandos IPC |
| `pnpm icons` | Recria os ícones do app após editar `src/assets/figmify.svg` |

Suítes opcionais (`pnpm test:template`, `pnpm test:browser`, `pnpm test:fast-refresh`, `pnpm test:compat`), manutenção de fixtures/snapshots e análise estática com Semgrep (`pnpm lint:semgrep`, `pnpm test:semgrep`) estão documentadas em [docs/testes-e-qualidade.md](docs/testes-e-qualidade.md).

## Documentação

| Documento | Conteúdo |
| --- | --- |
| [docs/guia-de-uso.md](docs/guia-de-uso.md) | Projetos, templates, aparência, Canvas & IR, protótipos, copiar/colar com o Figma, imagens/instâncias, Design Systems, Code Connect e Componentes |
| [docs/code-e-agente.md](docs/code-e-agente.md) | Fluxo em Code, navegador Chrome compartilhado, recuperação de capturas, Fast Refresh, comparação visual 1×, skills, sessão ACP, agentes (**Devin CLI**, **Claude Code**, **Codex**), permissões e limites |
| [docs/testes-e-qualidade.md](docs/testes-e-qualidade.md) | Suítes automatizadas, manutenção de fixtures, Semgrep e compatibilidade com arquivos reais do Figma |
| [docs/product-decisions.md](docs/product-decisions.md) | Decisões permanentes de produto e contratos comportamentais |
| [docs/README.md](docs/README.md) | Índice geral de documentação, análises técnicas, especificações e arquivo histórico |

---

O recálculo de métricas de texto usa a fonte [Inter 3.19](https://github.com/rsms/inter/releases/tag/v3.19), incluída sob a [SIL Open Font License](src-tauri/fonts/Inter-LICENSE.txt).
