# Fontes locais e quebras de linha

Ao abrir um arquivo, o Figmify procura a família pelo nome nas fontes instaladas. Se ela faltar, procura uma alternativa local da tabela abaixo. A última opção é a [Inter incluída no aplicativo](../src-tauri/fonts/Inter-LICENSE.txt). Abrir, editar, copiar ou salvar o desenho não baixa fontes. A descoberta consulta as pastas de fontes do sistema e do usuário uma vez por sessão.

| Família pedida | Alternativa se disponível |
| --- | --- |
| SF Pro, Segoe UI, Helvetica Neue | Inter |
| Arial, Helvetica | Arimo |
| Times New Roman, Courier New | Tinos, Cousine, respectivamente |
| Calibri, Cambria | Carlito, Caladea, respectivamente |
| Menlo, Consolas, SF Mono | JetBrains Mono |
| Gotham, Futura | Montserrat, Jost, respectivamente |
| PingFang, Microsoft YaHei e JhengHei | Noto Sans SC, TC ou HK, conforme a região |
| Hiragino Sans, Yu Gothic, Meiryo | Noto Sans JP |
| Apple SD Gothic Neo, Malgun Gothic | Noto Sans KR |

No Canvas, abra o aviso de **fontes ausentes** para consultar cada família original, sua substituta e a quantidade de textos afetados. Clique na entrada para localizar um deles. O inspetor continua mostrando o nome gravado no arquivo. Depois de instalar uma fonte por conta própria, reabra o aplicativo. A lista de ausentes também chega ao agente na IR.

## Como o texto é medido

O comando local `layout_canvas_text` recebe lotes com até 128 caixas e 1 MiB de caracteres. A janela reaproveita o resultado enquanto o texto e a largura daquela camada forem os mesmos. O retorno contém nomes e métricas, sem caminhos ou arquivos de fontes. Enquanto aguarda a resposta, se ela falhar ou se uma caixa exceder o limite, a janela usa a medição do navegador.

O backend usa `fontdb` para encontrar a face e o índice da coleção, `rustybuzz` para posicionar os glifos e `ttf-parser` para desenhar os contornos. Aplica o peso e a inclinação nas fontes que oferecem esses eixos. Os trechos de uma linha seguem a ordem visual Unicode, inclusive em texto misto com escrita da direita para a esquerda. Quebras forçadas respeitam grupos de caracteres, como uma letra com acento combinante. Uma caixa de largura automática conserva as quebras digitadas. Caixas com truncamento explícito recebem reticências quando excedem o limite de linhas.

O DOM, o texto do Skia, o PNG e o SVG usam os mesmos intervalos e avanços. Ao recalcular `derivedTextData`, o gravador deriva os contornos e as linhas desse mesmo cálculo. O arquivo conserva os nomes originais e reaproveita os glifos já presentes enquanto o texto e as métricas não mudarem.

Uma família pode cobrir apenas parte dos caracteres. Para textos árabes, hebraicos e do leste asiático, o cálculo também procura glifos em outras famílias locais. O aviso lista essas famílias junto da substituta principal. Sem nenhuma face compatível, o resultado depende dos caracteres disponíveis. A suavização do navegador e uma versão diferente da fonte podem mudar pixels. Um SVG aberto fora do Figmify depende das fontes do leitor.

## Como validar

```sh
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- figma::fonts figma::text_layout figma::roundtrip
node --experimental-strip-types --test tests/fonts.test.mjs tests/figmaClipboard.test.mjs
pnpm build
pnpm exec playwright test --config tests/studio/playwright.config.mjs template.spec.mjs rendering.spec.mjs
```

Os testes Rust comparam larguras e intervalos de caracteres das linhas do Canvas e da gravação. Os cenários do Studio simulam a resposta IPC, verificam as duas renderizações e o SVG, e registram tentativas de acesso externo.
