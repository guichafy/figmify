# Desempenho do Canvas

Uma edição retém o estado anterior e o novo. Cada estado aponta para o vetor de páginas, cada página para suas camadas. A primeira escrita numa camada compartilhada copia seus campos e os ponteiros para seus filhos. As outras páginas e subárvores continuam compartilhadas. O histórico guarda até 100 entradas por documento. Desfazer e refazer trocam os ponteiros e recuperam os conjuntos de IDs modificados e removidos que o gravador do arquivo usa. Propagação de componentes, variáveis e recálculo de layout ainda podem percorrer várias camadas.

O protocolo incremental da #24 compara as camadas com a última revisão enviada. Um ponteiro igual dispensa a comparação dos campos e dos filhos. A janela aplica as mudanças à revisão indicada, descarta respostas atrasadas e pede o estado completo quando perde uma revisão. As imagens continuam fora da árvore JSON, identificadas pelo hash.

## Renderização

A partir de 256 camadas, o Skia divide a tela em quadrados de 256 pixels físicos. Cada entrada contém uma imagem do Skia e a camada de texto, na escala estabilizada e na revisão local da cena. Para decidir quais camadas desenhar em cada quadrado, o índice espacial inclui traços, sombras e desfoque nos limites da camada antes de aplicar a rotação e o espelhamento dela e de seus ancestrais. Mover um objeto descarta os quadrados das caixas antiga e nova, incluindo traços e sombras. Rotações, máscaras e mudanças nos recursos de pintura podem exigir invalidar a cena toda. Arrastar uma camada e editar texto usam o desenho direto, assim como telas pequenas.

Durante o zoom, o Canvas amplia ou reduz o último nível pronto. Após 150 ms sem mudar de escala começa a substituí-lo. A cada quadro há 6 ms para iniciar novos quadrados, e o desenho já iniciado termina mesmo que ultrapasse esse tempo. Os mais antigos saem primeiro. O limite é de 192 entradas ou duas telas, o que for maior. Na falta de uma superfície auxiliar, o Canvas volta ao desenho direto.

## Como reproduzir

Execute na raiz, após instalar as dependências e o Chromium do Playwright.

```sh
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib persistent_history_shares -- --nocapture
node --experimental-strip-types --test tests/tiles.test.mjs tests/workspaceSync.test.mjs
pnpm build
pnpm exec playwright test --config tests/studio/playwright.config.mjs tiles.spec.mjs --workers=1
```

No ensaio local em perfil de teste, a cena sintética de 10.103 camadas passou por 50 edições, 50 comandos de desfazer e 50 de refazer em cerca de 406 ms. A primeira resposta tinha 8.347.543 bytes. O maior patch tinha 1.287 bytes. O histórico reteve 10.303 camadas distintas, quatro a mais por edição. A contagem de alocações de camadas mede o compartilhamento diretamente e exclui outros custos do processo, como a memória do driver de vídeo.

No Chromium, 40 eventos de roda em quadros consecutivos sobre uma grade de 10.000 retângulos deram os intervalos abaixo. Não houve rasterização durante o zoom. O teste também espera a volta à escala nítida. A velocidade depende da máquina, do conteúdo e da carga em paralelo.

| Janela | Mediana | Percentil 95 | Tiles durante o gesto |
| --- | ---: | ---: | ---: |
| 1100 × 700 | 8,4 ms | 9,8 ms | 11 |
| 1440 × 900 | 8,3 ms | 10,0 ms | 16 |

O teste unitário percorre outras 500 posições de pan e verifica o limite do cache e a liberação dos recursos após o descarte.
