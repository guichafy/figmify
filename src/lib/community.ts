/**
 * The address of a file in the Figma Community, without what tracks the visit, or null. It is only
 * checked here and opened in the browser of the person: Figmify never requests it. The same rule is in
 * `src-tauri/src/workspace/origin.rs`.
 */
export function communityLink(text: string): string | null {
  const found = /^(?:https?:\/\/)?(?:www\.)?figma\.com\/community\/file\/(\d{1,30})(?:\/([A-Za-z0-9%._~-]{1,200}))?\/?(?:[?#]\S*)?$/i.exec(text.trim());
  if (!found) return null;
  const [, id, slug] = found;
  return `https://www.figma.com/community/file/${id}${slug ? `/${slug}` : ""}`;
}

/** Commands keep the names they have in Figma, which has no Portuguese version of this menu. */
export const downloadSteps: readonly { title: string; detail: string }[] = [
  { title: "Clique em Open in Figma", detail: "Entre na sua conta. O Figma cria uma cópia nos seus rascunhos." },
  { title: "Na cópia, pressione ⌘/", detail: "No Windows e no Linux, Ctrl+/. O menu de ações abre." },
  { title: "Escolha Save local copy", detail: "Digite o nome do comando e pressione Enter. Um arquivo grande pode demorar." },
  { title: "Volte e selecione o arquivo .fig", detail: "Ele costuma estar na pasta de downloads." },
];

/** Suggestions. The person writes what the page of the template says. */
export const commonLicenses = ["CC BY 4.0", "MIT", "Community Paid Resource License"];
