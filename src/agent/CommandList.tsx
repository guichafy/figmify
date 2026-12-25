/** Commands that a person approves. Numbered, so that a long one that wraps is still one command. */
export function CommandList({ commands }: { commands: string[] }) {
  return (
    <>
      <p className="text-xs font-medium text-muted">
        {commands.length === 1 ? "1 comando será executado" : `${commands.length} comandos serão executados, em ordem`}
      </p>
      <ol
        tabIndex={0}
        aria-label="Comandos que serão executados"
        className="figmify-scroll max-h-52 list-outside list-decimal space-y-1.5 overflow-y-auto rounded-md border border-line bg-panel py-3 pr-3 pl-9 font-mono text-xs marker:font-sans marker:text-muted"
      >
        {commands.map((command, index) => (
          <li key={index} className="wrap-anywhere whitespace-pre-wrap">{command}</li>
        ))}
      </ol>
    </>
  );
}
