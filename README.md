# FigForge Studio

Aplicativo desktop construído com **Tauri v2 (Rust + React 19 + TypeScript + Tailwind CSS v4)** para converter projetos Figma em código aderente a **múltiplos Design Systems** de forma 100% independente da API/Dev Mode da Figma — decodificando diretamente arquivos `.fig` (formato binário **Kiwi**) e payloads do clipboard da Figma, com experiência de canvas estilo Figma Dev Mode, **Local Code Connect visual lado a lado**, **Storybook Híbrido / Workbench** e geração de código via **Agent Client Protocol (ACP v1)** conectado ao **Devin CLI (`devin acp`)**.

## Arquitetura & Funcionalidades

- **Parser Offline `.fig` & Clipboard Kiwi (`src-tauri/src/figma/`)**
  - Decodificador dinâmico em Rust puro para o schema binário **Kiwi** (varint, ZigZag, float32 rotacionado de Evan Wallace, structs, messages, enums) + descompressão automática **Zstd / raw DEFLATE / Zlib**.
  - Suporta múltiplos `.fig` simultâneos no mesmo workspace (ex.: `DesignSystem.fig` + `Screens.fig`) com resolução cruzada local de instâncias por `componentKey` e nome canônico, além de colar direto da Figma (`Cmd+V` com `<!--(figma)...(/figma)-->`).
- **Canvas & IR estilo Figma Dev Mode (`src/components/CanvasViewport.tsx`, `InspectorPanel.tsx`, `LayerTree.tsx`)**
  - Canvas infinito 2D com cursores dedicados (`V` Select, `H`/Espaço Hand Pan, `M`/Alt Redlines de distância em `#FF3366`, `Z` Zoom no cursor), réguas de pixels (`Shift+R`), alças de seleção nítidas, breadcrumb clicável e sincronia bidirecional de hover com a árvore de camadas.
  - Inspetor lateral com abas **`Inspect`**, **`Design`** e **`IR & Audit`**, Box Model visual do Auto Layout, swatches de cores/tokens e snippets adaptados à stack (`CSS`, `TSX` ou `Tailwind`).
- **Multi-Design System em 3 Camadas (`src-tauri/src/design_systems/`)**
  - Separa **1. Design System (Marca/Visual)**, **2. Arquitetura/Spec** (`proprietary-ds`, `material-design`, `shadcn-registry`, `npm-package`, `local-custom`) e **3. Primitivos Headless** (`proprietary`, `material-ui`, `radix-ui`, `base-ui`, `react-aria`, `native`).
  - Presets prontos: **Banco Laranja DS** (stack proprietária independente sem Tailwind/shadcn), **Material Design 3 (Google / MUI)**, **Cupertino UI** (`shadcn-registry` + `base-ui`), **shadcn/ui (Default)** (`shadcn-registry` + `radix-ui`) e **Acme DS**, além de suporte a criar/clonar N Design Systems customizados e importar `registry.json` / detectar `components.json`.
- **Code Connect Visual Lado a Lado (`src/components/CodeConnectView.tsx`)**
  - Comparação visual **Figma (`.fig`) vs. Design System (React / Storybook)** em modo **Lado a Lado** ou **Sobreposição (Onion-Skin)**, diagnóstico claro de pendências/ausências no repositório, auto-descoberta e atalho direto para criar componentes ausentes via Devin (ACP).
- **Storybook Híbrido & Workbench (`src-tauri/src/storybook/`)**
  - Conecta em Storybooks existentes (`index.json`/`stories.json` + iframe) e oferece Workbench embutido escaneando `.tsx` + interfaces `*Props` para repositórios sem Storybook.
- **Design Tokens (W3C DTCG) & Detector de Drift (`src-tauri/src/figma/tokens.rs`)**
  - Exporta **W3C DTCG JSON**, **CSS Custom Properties** e **Tailwind v4 `@theme`**, sinalizando cores hardcoded sem vínculo com tokens.
- **Harness ACP v1 (`devin acp`) + Servidor MCP Embutido (`src-tauri/src/acp/`, `src-tauri/src/mcp_server/`)**
  - Cliente Tokio assíncrono **JSON-RPC 2.0 sobre `stdio`** para `devin acp`, com streaming `session/update`, aprovações de `session/request_permission`, callbacks `fs/read_text_file` / `fs/write_text_file` isolados ao repositório alvo e servidor MCP embutido (`--mcp-server`) injetado em `session/new.mcpServers` (7 ferramentas, incluindo `get_active_design_system`).
  - Inclui simulador ACP v1 real sobre `stdio` (`--acp-mock-agent`) para testes locais sem credenciais.

## Como executar

### Pré-requisitos
- Rust (`cargo` / `rustc` 1.80+)
- Node.js 20+ e `pnpm`
- Opcional para geração real: `devin-cli` instalado e autenticado (`devin auth login` ou `WINDSURF_API_KEY`)

### Desenvolvimento, Testes e Build

```bash
pnpm install
pnpm tauri:dev

# TypeScript + build de produção do frontend
pnpm build

# Suíte de testes unitários Rust
pnpm test:rust

# Build desktop nativo
pnpm tauri:build
```
