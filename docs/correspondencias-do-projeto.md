# Componentes, tokens e ícones do projeto

Em **Code → Code Connect → Vínculos Figma**, clique em **Sugerir vínculos**. O relatório mostra a API encontrada, as propriedades que faltam e alternativas próximas. Um vínculo salvo cujo export sumiu do catálogo local aparece como pendência. Revise alterações antes de salvar. A busca não altera os perfis nem o arquivo de compatibilidade.

- Os nomes são comparados por bigramas, sem segmentos de variantes como `Size=Large`. Cada prop compatível soma 0,06 até quatro props. Uma diferença de até 0,05 sinaliza ambiguidade. A ordem de desempate usa o import, o componente e o arquivo.
- **Escalas e tokens** também aparece ao detectar tokens na aba **Tokens**. A etapa numérica deve coincidir inclusive na busca por cor. `rounded/lg` corresponde a `--radius-lg`. Em Tailwind v4, `spacing/4` pode usar `p-4` e `gap-4` sem declarar uma variável. As alternativas e definições em mais de um arquivo ficam separadas. As utilidades nativas nunca são gravadas como variáveis CSS.
- **Ícones** agrupa vetores nomeados e resolve arquivos SVG locais e os 32 nomes Lucide conhecidos do kit quando o projeto declara `lucide-react`. A análise estática distingue `currentColor`, cor fixa e pintura mista. Uma imagem carregada por URL não herda a cor do elemento pai. O aplicativo não injeta o SVG na página e não executa pacotes.

A ponte ao vivo de Code oferece `get_design_grounding` e `icon_map` com argumentos vazios. A primeira usa o mesmo relatório da interface, incluindo `matchedProps`, `unmatchedProps`, `ambiguousWith`, `staleOverride` e `ambiguousFrom`. A segunda devolve apenas os ícones. O resultado é uma sugestão baseada no catálogo local. Confira o export e as dependências do projeto antes de usar.
