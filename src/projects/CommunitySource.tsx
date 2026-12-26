import { ExternalLink } from "lucide-react";
import { commonLicenses, communityLink, downloadSteps } from "../lib/community";
import { label } from "./ProjectFields";

export interface CommunityDetails {
  link: string;
  author: string;
  license: string;
}

interface CommunityFieldProps {
  value: CommunityDetails;
  onChange: (value: CommunityDetails) => void;
  onOpen: (url: string) => void;
}

/** The link of a template, which only opens in the browser of the person. */
export function CommunityLinkField({ value, onChange, onOpen }: CommunityFieldProps) {
  const url = communityLink(value.link);
  const invalid = value.link.trim() !== "" && !url;
  return (
    <div>
      <label className={label} htmlFor="community-link">Link da Community <span className="font-normal text-muted">(opcional)</span></label>
      <div className="flex gap-2">
        <input id="community-link" type="url" className="project-field" placeholder="https://www.figma.com/community/file/…"
          aria-describedby="community-link-hint" aria-invalid={invalid} autoComplete="off" spellCheck={false}
          value={value.link} onChange={event => onChange({ ...value, link: event.target.value })} />
        <button type="button" disabled={!url} onClick={() => url && onOpen(url)}
          className="inline-flex h-[42px] shrink-0 items-center gap-2 rounded-lg border border-line bg-panel px-3 text-[13px] font-medium text-body enabled:hover:border-accent/60">
          <ExternalLink size={15} aria-hidden="true" />Abrir
        </button>
      </div>
      <p id="community-link-hint" className={`mt-1.5 text-xs ${invalid ? "text-danger" : "text-muted"}`}>
        {invalid ? "Use o endereço da página de um arquivo, como https://www.figma.com/community/file/123."
          : "Não tem o arquivo ainda? O link abre no seu navegador, e o Figmify mostra como salvar a cópia."}
      </p>
    </div>
  );
}

export function CommunityCredit({ value, onChange }: Omit<CommunityFieldProps, "onOpen">) {
  if (!communityLink(value.link)) return null;
  return (
    <fieldset>
      <legend className="sr-only">Crédito do template</legend>
      <div className="grid grid-cols-2 gap-3">
        <div className="min-w-0">
          <label className={label} htmlFor="community-author">Autor</label>
          <input id="community-author" className="project-field" maxLength={200} placeholder="Ex. Estúdio Azul"
            value={value.author} onChange={event => onChange({ ...value, author: event.target.value })} />
        </div>
        <div className="min-w-0">
          <label className={label} htmlFor="community-license">Licença</label>
          <input id="community-license" className="project-field" maxLength={200} placeholder="Ex. CC BY 4.0" list="community-licenses"
            value={value.license} onChange={event => onChange({ ...value, license: event.target.value })} />
          <datalist id="community-licenses">
            {commonLicenses.map(name => <option key={name} value={name} />)}
          </datalist>
        </div>
      </div>
      <p className="mt-1.5 text-xs text-muted">Confira na página do template. O README do projeto recebe o crédito pronto. A CC BY 4.0 exige que ele apareça.</p>
    </fieldset>
  );
}

export function CommunitySteps() {
  return (
    <section aria-labelledby="community-steps" className="w-full max-w-[340px] rounded-xl border border-line bg-panel p-5 text-left shadow-control">
      <h2 id="community-steps" className="text-sm font-semibold text-ink">Do link ao arquivo</h2>
      <ol className="mt-3 space-y-3">
        {downloadSteps.map(({ title, detail }, index) => (
          <li key={title} className="flex gap-3">
            <span className="grid size-6 shrink-0 place-items-center rounded-full bg-selected text-xs font-semibold text-accent" aria-hidden="true">{index + 1}</span>
            <span className="min-w-0">
              <span className="block text-[13px] font-medium text-ink">{title}</span>
              <span className="mt-0.5 block text-xs leading-5 text-muted">{detail}</span>
            </span>
          </li>
        ))}
      </ol>
      <p className="mt-4 border-t border-line pt-3 text-xs text-muted">O Figmify não entra no Figma nem baixa o arquivo por você.</p>
    </section>
  );
}
