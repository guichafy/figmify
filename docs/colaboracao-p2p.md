# RFC 55-D — Edição compartilhada do Canvas em rede local

**Situação** · Proposta para um experimento isolado. Esta versão do Figmify segue sem serviço de colaboração, descoberta de pares ou portas abertas por esse recurso.

## Decisão proposta

Testar um documento de tipos compartilhados em Rust com Yrs, transportado por uma conexão direta entre dois aplicativos desktop via iroh/QUIC. O computador que abriu o arquivo recebe os pedidos para entrar e é o único responsável por gravar o original. Os dois editores mantêm réplicas completas da parte compartilhada, inclusive enquanto a rede cai. O primeiro experimento limita a sessão a uma página, um convidado e uma rede local com roteamento direto. A edição individual continua disponível com todas as interfaces de rede desligadas.

O critério decisivo é conseguir abrir, editar, salvar, recuperar e encerrar sem conta, sinalização pública, relay, DNS externo ou API do Figma. A rede local pode bloquear tráfego direto entre clientes. Nesse caso, informar que o par está inacessível e oferecer exportar uma cópia local. Atravessar NAT pela internet fica fora deste escopo.

## Alternativas

| Alternativa | Vantagem | Custo ou risco para o Figmify |
| --- | --- | --- |
| Yjs + WebRTC na webview | Facilita um futuro participante web. [y-webrtc](https://github.com/yjs/y-webrtc) oferece um provedor pronto e sinalização configurável. | Seria preciso substituir a sinalização pública, controlar candidatos de rede, validar disponibilidade de WebRTC nas webviews e reconciliar a cópia JavaScript com a transação Rust. |
| Yrs + iroh no backend | [Yrs](https://docs.rs/yrs/latest/yrs/) implementa os tipos compartilhados em Rust. O [construtor de endpoint](https://docs.rs/iroh/latest/iroh/endpoint/struct.Builder.html) permite controlar os relays e a busca de endereços. A validação fica perto do editor. | Adiciona dependências nativas e um protocolo de sessão próprio. É preciso provar que o perfil direto não inicia descoberta, consultas ou tráfego de manutenção externo. |
| Replicar a fila de comandos na ordem de chegada | Aproveita a interface atual de edição. | Índices, deslocamentos, IDs gerados e desfazer dependem do estado anterior. Duas réplicas podem aplicar a mesma lista em ordens diferentes e divergir. |

A viabilidade depende sobretudo da convergência do grafo e da preservação do arquivo. Antes de escolher versões, medir o tamanho do binário, a compatibilidade entre sistemas e o uso de memória com duas cópias da página. Uma eventual interoperabilidade com Yjs exige testes cruzados de versões e formatos de atualização.

## Fronteira da sessão

1. O anfitrião escolhe uma página, revisa os componentes, tokens e imagens necessários e autoriza o compartilhamento. Se as dependências incluírem conteúdo fora do conjunto aprovado, bloquear a abertura ou oferecer uma cópia destacada. Importar somente uma projeção permitida. O arquivo Kiwi original, dados de plugins arbitrários, miniaturas, caminhos e outras páginas permanecem locais.
2. Criar um identificador aleatório de sessão e uma identidade temporária por participante. Exibir um convite de uso único com expiração curta, identidade do anfitrião e endereço local escolhido. Comparar a identidade autenticada do transporte com a do convite. O anfitrião confere o pedido e concede leitura ou edição. Usar as primitivas da biblioteca de transporte e o armazenamento protegido do sistema. Nunca registrar convites ou conteúdo.
3. Estabelecer um canal autenticado e cifrado ponta a ponta com protocolo e versão explícitos. Desligar descoberta pública, relay, publicação de endereços, telemetria e sondagens externas. Aceitar apenas o endereço selecionado para a sessão. Não habilitar o modo se uma plataforma for incapaz de cumprir essas restrições.
4. Negociar versão do esquema, capacidades e limites. O anfitrião envia uma projeção inicial e o vetor de estado. Trocar apenas as atualizações faltantes na reconexão, conforme o [protocolo de atualizações do Yjs](https://docs.yjs.dev/api/document-updates). Separar presença efêmera, como cursor e seleção, em mensagens descartáveis. Não guardar presença no histórico.
5. Encerrar invalida o convite, a autorização e a identidade daquela sessão. Fechar os canais e interromper tarefas antes de liberar o documento. Um participante revogado pode conservar o conteúdo já recebido. Explicar esse limite antes do convite. Se ainda houver trabalho local sem confirmação, oferecer salvá-lo em uma cópia e exigir nova autorização para reintegrá-lo.

## Como representar EditorOp

Manter [EditorOp](../src-tauri/src/editor/ops.rs) e [execute_transaction](../src-tauri/src/editor/mod.rs) como entrada local. A projeção compartilhada vem da diferença entre estados autorais válidos antes e depois da transação. Publicar uma atualização por transação confirmada. A origem remota entra por um adaptador interno tipado, sem acesso a IPC genérico. Uma atualização recebida nunca volta como edição local.

| Dado | Representação e regra de conflito |
| --- | --- |
| Identidade | Identificador estável de réplica e contador por objeto novo. Manter uma tabela de correspondência com GUIDs do arquivo. Apenas o anfitrião aloca os GUIDs definitivos ao materializar o arquivo. Incluir referências de instâncias, variáveis, interações e trilhas do Grid. |
| Propriedades | Mapa por camada e por campo. Usar o resultado determinístico do CRDT para escritas concorrentes no mesmo campo. Agrupar campos inseparáveis, como transformação e âncora durante uma mudança de pai. Valores absolutos eliminam dependência da ordem de movimentos. |
| Hierarquia e ordem | Um único registro de pai e posição por filho. Desempatar posições iguais por ID estável. Na projeção, quebrar um ciclo sempre na mesma aresta, escolhida pelo maior ID do filho, e mover órfãos para uma área de recuperação determinística. Sinalizar o conflito aos dois editores. |
| Remoção e restauração | Manter marcador de exclusão. Uma alteração concorrente de estilo fica oculta. Uma restauração explícita cria nova identidade e preserva a anterior para auditoria. |
| Texto, instâncias e tokens | Primeiro experimento trata texto e segmentos como um valor atômico. Preservar os vínculos com o componente, as substituições e a coleção de origem. Rejeitar dependências ausentes ou ciclos de fórmulas antes da confirmação. A edição simultânea por caractere exige uma segunda fase. |
| Layout | Replicar tamanhos autorais, espaçamentos, trilhas, restrições e posição livre. Recalcular caixas derivadas pelo Taffy na mesma versão nas duas pontas. Evitar publicar o resultado derivado como uma edição nova. |

O convidado aplica a mudança de forma otimista. O anfitrião valida cada lote em uma réplica temporária com limites de bytes, expansão, profundidade, objetos e frequência por par. Bloquear comandos fora do subconjunto publicado, referências externas e alterações de campos protegidos. Rejeitar o lote inteiro em caso de erro. Somente lotes aceitos entram no estado confirmado. Uma recusa exige reconstruir a projeção do convidado a partir do último estado confirmado e reaplicar intenções pendentes ainda válidas. Uma cópia descartada pelo CRDT precisa de nova réplica ao reconstruir, sem reutilizar relógios antigos.

O histórico de cada participante rastreia somente a própria origem. Desfazer publica uma compensação do estado ainda pertencente àquela edição. Se outro participante tiver substituído o mesmo valor, pular esse campo e indicar o conflito. Restaurar uma página inteira destruiria trabalho legítimo. Conservar um diário local separado do arquivo compartilhado, com confirmação por lote, gravação atômica e compactação após um ponto confirmado em comum. O anfitrião detecta alteração externa do original antes de salvar e oferece uma cópia se necessário.

## Segurança e limites operacionais

A sessão permite operações de desenho em uma projeção. Nenhum par recebe acesso a diretórios, código, credenciais, processos, shell, configurações, navegador, ponte MCP, agentes ACP ou permissões de Canvas e Code. Não executar URLs, HTML, componentes de projeto, scripts ou instruções vindas do conteúdo. Toda referência a recurso deve apontar para um objeto aprovado da sessão, com tamanho e tipo verificados. Operações locais de repositório continuam sujeitas à validação de [acp/files.rs](../src-tauri/src/acp/files.rs).

Manter o protocolo do transporte separado de solicitações de edição. O anfitrião verifica o papel e a época da sessão a cada lote. Autorizações concedidas por uma sessão anterior não se transferem. Limitar concorrência, aplicar contrapressão, descartar presença antes de edições e desconectar pares que excedam cotas. Registros de diagnóstico guardam apenas contagens, categorias de erro e duração. Dados temporários da sessão devem ter retenção explícita e remoção após encerramento seguro.

## Validação e decisão de continuidade

- Executar réplicas em processos isolados com toda saída externa bloqueada. Verificar por captura local que não há contatos externos na abertura, edição, perda de rede, reconexão e encerramento. Repetir com todas as interfaces desligadas para o editor individual.
- Injetar duplicação, atraso, reordenação e partições. Gerar sequências de criar, mover, excluir, agrupar, trocar variantes, alterar modos, desfazer e refazer. Comparar a projeção canônica após a troca completa e reabrir o arquivo salvo. Exigir zero divergências, ciclos ou referências quebradas.
- Exercitar acesso somente leitura, revogação durante envio, lote inválido, totais acima da cota, versão incompatível, interrupção durante a gravação e mudança externa do arquivo. Conferir que o último documento confirmado permanece recuperável.
- Medir em uma página de 10 mil nós o atraso local, o atraso percebido pelo par, bytes por transação, pico de memória e tempo de recuperação. Metas propostas para o experimento em LAN são p95 de até 16 ms de trabalho adicional local e 150 ms até a atualização remota. Ainda não há medições.
- Só avançar para mais participantes após validar essas condições nas plataformas suportadas. Se a configuração de rede direta exigir um serviço externo, se o custo de validação impedir edição fluida ou se alterações simultâneas perderem dados, interromper o piloto e manter o editor individual intacto.
