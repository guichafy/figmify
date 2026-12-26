/** Stands in for a screen of the design until its page is written. */
export function PendingScreen({ name, file }: { name: string; file: string }) {
  return (
    <main className="mx-auto flex min-h-screen max-w-3xl flex-col justify-center gap-4 px-6 py-16">
      <p className="text-sm font-medium">Falta implementar esta tela</p>
      <h1 className="text-4xl font-bold tracking-tight break-words">{name}</h1>
      <p className="border-l-4 border-brand pl-4">
        No Figmify, selecione a tela no Canvas e clique em <strong>Implementar</strong>. O código
        dela fica em <code className="break-words">{file}</code>.
      </p>
      <a href="#/" className="w-fit underline">
        Ver todas as páginas
      </a>
    </main>
  );
}
