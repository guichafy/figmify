/** Commands that a person approves. Numbered, so that a long one that wraps is still one command. */
export function CommandList({ commands, label }: { commands: string[]; label: string }) {
  return (
    <>
      <p className="text-xs font-medium text-muted">{label}</p>
      <ol
        tabIndex={0}
        aria-label={label}
        className="figmify-scroll max-h-52 list-outside list-decimal space-y-1.5 overflow-y-auto rounded-md border border-line bg-panel py-3 pr-3 pl-9 font-mono text-xs marker:font-sans marker:text-muted"
      >
        {commands.map((command, index) => (
          <li key={index} className="wrap-anywhere whitespace-pre-wrap">{command}</li>
        ))}
      </ol>
    </>
  );
}
