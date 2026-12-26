// Shared by the toolbars, keyboard handler and command palette.
export const commands = {
  canvas: { group: "Canvas", label: "Canvas", shortcut: "1" },
  prototype: { group: "Canvas", label: "Protótipo", shortcut: "2" },
  tokens: { group: "Design System", label: "Tokens", shortcut: "3" },
  files: { group: "Code", label: "Arquivos", shortcut: "4" },
  browser: { group: "Code", label: "Navegador", shortcut: "5" },
  components: { group: "Design System", label: "Componentes", shortcut: "6" },
  connect: { group: "Design System", label: "Code Connect", shortcut: "7" },
  systems: { group: "Design System", label: "Gerenciar Design Systems" },
  theme: { group: "Design System", label: "Tema shadcn" },
  inspect: { group: "Navegador", label: "Inspecionar e corrigir" },
  play: { group: "Protótipo", label: "Reproduzir a partir da seleção" },
  projects: { group: "Projeto", label: "Projetos" },
  resume: { group: "Projeto", label: "Voltar ao projeto" },
  settings: { group: "Projeto", label: "Configurar agente", shortcut: "," },
  open: { group: "Projeto", label: "Abrir .fig" },
  library: { group: "Projeto", label: "Abrir .fig de Design System" },
  paste: { group: "Canvas", label: "Colar do Figma" },
  save: { group: "Canvas", label: "Salvar .fig", shortcut: "s" },
  undo: { group: "Canvas", label: "Desfazer", shortcut: "z" },
  redo: { group: "Canvas", label: "Refazer", shortcut: "shift+z" },
} as const;
export type CommandId = keyof typeof commands;
export type CommandHandlers = Record<CommandId, (() => void) | false | null | undefined>;

export function shortcut(id: CommandId) {
  const entry = commands[id];
  return "shortcut" in entry ? entry.shortcut : undefined;
}

function normalized(text: string) {
  return text.normalize("NFD").replace(/\p{Mark}/gu, "").toLowerCase();
}

export function commandMatches(query: string) {
  const words = normalized(query).trim().split(/\s+/);
  return (Object.keys(commands) as CommandId[]).filter((id) => {
    const { group, label } = commands[id];
    const text = normalized(`${group} ${label} ${id}`);
    return words.every((word) => text.includes(word));
  });
}
