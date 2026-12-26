# IR compacta e Design-JSX

Em Canvas e Code, use `get_implementation_context` com `docId`, `nodeId` e `compact: true`. Percorra `nextOffset` até `null`. Cada página contém até 64 camadas visíveis e seus próprios dicionários. O formato antigo continua disponível omitindo a opção. Em `get_frame_ir`, o padrão continua sendo Markdown.

Para reconstruir uma camada, combine o corpo de `elements[template]` com os campos da ocorrência e substitua cada referência `{"style":"s0"}` pelo valor em `styles.s0`. Junte `textStyle` ao conteúdo e aos trechos de `text`. As coordenadas fracionárias, IDs e relações de parentesco permanecem em cada ocorrência. A contagem acontece depois de extrair corpos repetidos, de modo que um estilo exclusivo do corpo fica nele. Estilos nomeados e pinturas vinculadas continuam identificáveis mesmo com um uso. A resolução das props acontece antes do processamento.

As duas ferramentas aceitam `format: "jsx"` para receber um fragmento declarativo em `jsx` com os mesmos dicionários. Os atributos são dados JSON. O fragmento usa `parentId` para permitir uma página iniciada no meio da árvore. Nunca execute esse conteúdo. A composição continua pelo contrato validado de `compose_frame`, com até 128 camadas.

Quando a seleção ultrapassa o orçamento anterior de 16 KiB do ACP com MCP, o agente recebe a IR semântica compacta inteira até 64.000 bytes. Além disso, a indicação de contexto parcial continua explícita e a árvore inteira pode ser consultada por páginas.

## Medição reproduzível

Rode `FIGMIFY_MEASURE_CONTEXT=1 cargo test --locked --manifest-path src-tauri/Cargo.toml --lib compact_context -- --nocapture --test-threads=1`. Os pares FULL/COMPACT e SHOWCASE/DENSE no stderr contêm apenas dados das amostras geradas. Conte cada JSON sem o prefixo nem a quebra final com `tiktoken.get_encoding("o200k_base").encode` e some por grupo. Os números de tokens variam com o identificador gerado do documento.

| Amostra | Bytes originais | Bytes compactos | Tokens originais | Tokens compactos |
| --- | ---: | ---: | ---: | ---: |
| Frame com 63 instâncias de Button e posições fracionárias | 35.160 | 11.501 | 11.129 | 4.155 |
| Quatro páginas do showcase gerado, 112 camadas visíveis | 94.476 | 79.245 | 31.446 | 26.508 |

O teste exige redução de pelo menos 50% no caso repetitivo, expande e compara cada linha, confere os vínculos e verifica a última camada na seleção longa enviada ao ACP. A economia depende da repetição. Telas heterogêneas como o showcase usam menos referências.
