import { Examples } from "@/components/Examples";
import { project } from "@/project";

export default function App() {
  return (
    <main className="mx-auto flex min-h-screen max-w-3xl flex-col gap-10 px-6 py-16">
      <header>
        <p className="text-sm text-slate-600">{project.designSystem}</p>
        <h1 className="mt-1 text-4xl font-bold tracking-tight break-words">{project.name}</h1>
      </header>

      <Examples />

      <section className="border-l-4 border-brand pl-4">
        <h2 className="font-semibold">Próximo passo</h2>
        <p className="mt-1 text-slate-700">
          Volte ao Canvas e clique em <strong>Implementar</strong> para transformar uma tela em
          código. Esta página fica em <code>src/App.tsx</code> e pode ser substituída.
        </p>
      </section>
    </main>
  );
}
