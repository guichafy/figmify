# Decisões de produto do Figmify

Registro das decisões de comportamento que devem ser preservadas nas alterações de código. Quando houver uma inconsistência que exija mudar um desses contratos, apresente alternativas, consequências e uma recomendação antes de alterar o comportamento.

## Contratos principais por área

| Área | Comportamento combinado |
| --- | --- |
| **Figma offline** | A leitura e a gravação de `.fig` e do clipboard Kiwi são 100% locais, sem API do Figma, sem token e sem cache externo de imagens. |
| **Canvas & IR → Code** | O chat do Canvas cria e edita o desenho local. **Implementar** prepara o pedido de Code com seleção e Design System. Cada área mantém rascunho, histórico, permissões e sessão ACP próprios, com um pedido por vez. A geometria segue o arquivo `.fig`. |
| **Code Connect** | Vive dentro de **Code**. Usa componentes reais do repositório, verificando imports, props e variantes. O catálogo de demonstração Banco Laranja foi removido. Perfis de projeto ficam em `.figmify/design-systems.json`. |
| **Navegador compartilhado** | Chrome isolado em perfil temporário. A pessoa e o Chrome DevTools MCP usam a mesma aba. Compartilhar vem marcado para agentes locais e pode ser desmarcado antes de abrir. Abrir ou fechar a aba compartilhada encerra a sessão ACP de Code (o histórico visível permanece, mas a próxima sessão começa sem o contexto anterior). |
| **Permissões do agente** | Modos `Manual`, `Edit`, `Smart` e `Bypass`. Em `Manual`, permitir revisão integral sob demanda de comandos longos e da função JavaScript de `evaluate_script`, com aprovação individual. |
| **Fast Refresh** | Detectar React com Vite sem plugin e exibir arquivos e comando antes de aplicar. Após editar, o agente deve aguardar a atualização e confirmar o efeito no DOM via MCP; se não conseguir confirmar, deve suspender correções e pedir autorização antes de recarregar. Quando o servidor local estiver gerenciado pelo Figmify, oferecer reinício direto no banner de sucesso. |
| **Servidor local em Code** | Detectar servidores Node/JS (`package.json` na raiz e workspaces, via `pnpm`, `npm`, `yarn` ou `bun`) sem executar código do repositório. Exigir confirmação única por projeto/script antes da primeira execução; invalidar a confiança se o script mudar. Ao detectar a URL local, preencher a barra do **Navegador** sem abrir o Chrome nem encerrar a sessão ACP automaticamente; parar ou reiniciar preserva a aba do Chrome e pode ser feito mesmo com o agente ativo. Informar a URL ativa ao agente de Code e encerrar o grupo de processos ao trocar de projeto/repositório ou sair do app (sem derrubar ao trocar Design System ou configurações ACP). |
| **Prévia salva em Code** | Em Code compartilhado, comparar o conteúdo dos arquivos no início e no fim do pedido. Exigir mudança real nos arquivos e edição registrada pelo ACP ou mudança visual — cobrindo edições pelo terminal e descartando alterações revertidas. O PNG em `.figmify/preview-<id>.png` conserva a posição da aba; movimento isolado não gera versão. |
| **Recuperação de capturas** | Manter a imagem anterior, tentar atualizar após 0,5 s, 1 s e 2 s e oferecer **Tentar novamente**. Refazer uma captura nunca repete clique, navegação ou recarga. Preservar a sessão e o estado encontrado; a rolagem após uma recarga solicitada fica a cargo do Chrome. |
| **Comparação visual** | Reutilizar a referência DOM/SVG do Canvas em memória enquanto seleção, dimensões e conteúdo forem iguais. Medir o site na origem, estabilizar animações e restaurar a aba. Se duas capturas separadas por pelo menos 100 ms diferirem, suspender a medição, avisar o agente e manter a prévia funcionando. |
| **Proteção contra perda de dados** | Pedir confirmação antes de descartar alterações não salvas (trocar de projeto, remover documento, reabrir arquivo ou fechar a janela / `⌘Q`). Gravações de `.fig`, exportações e `figmify.connect.json` usam substituição atômica. |
| **Identidade e migração** | Identificadores `dev.figmify.app`, `.figmify/`, `figmify.connect.json`, chaves `figmify.*` e metadados `figmify` do `.fig` não mudam sem pedido explícito. Nomes legados (`figforge`, `vibe web`) não mantêm fallback. |

## Ponto em aberto herdado de investigações anteriores

- **Conexão CDP encerrada intermitentemente:** em uma rodada histórica de estresse, uma conexão CDP encerrou na 32ª navegação (causa não reproduzida nas três séries seguintes de 160 navegações). Se voltar a ocorrer, separe falha de transporte, encerramento do processo e resposta CDP incompleta em teste isolado sem URLs privadas; **não** adicione recarga automática para mascarar o sintoma.
