import { Examples } from "@/components/Examples";
import { useExampleItems } from "@/lib/exampleItems";
import { project } from "@/project";

export default function App() {
  return (
    <main className="mx-auto flex min-h-screen max-w-3xl flex-col gap-10 px-6 py-16">
      <header>
        <p className="text-sm text-muted-foreground">{project.designSystem}</p>
        <h1 className="mt-1 text-4xl font-bold tracking-tight break-words">{project.name}</h1>
      </header>

      <Examples />

      <section id="dados">
        <h2 className="font-semibold">Dados de exemplo</h2>
        <p className="mt-1 mb-4 text-muted-foreground">
          Esta lista vem de <code>GET /api/exemplo</code>. Durante o desenvolvimento, quem responde é{" "}
          <code>src/mocks/handlers.ts</code>.
        </p>
        <ExampleList />
      </section>

      <section className="border-l-4 border-brand pl-4">
        <h2 className="font-semibold">Próximo passo</h2>
        <p className="mt-1 text-muted-foreground">
          Volte ao Canvas e clique em <strong>Implementar</strong> para transformar uma tela em
          código. Esta página fica em <code>src/App.tsx</code> e pode ser substituída.
        </p>
      </section>
    </main>
  );
}

function ExampleList() {
  const result = useExampleItems();
  if (result.status === "loading") return <p role="status">Carregando…</p>;
  if (result.status === "error") return <p role="alert">Não foi possível carregar os itens.</p>;
  if (result.items.length === 0) return <p>Nenhum item por enquanto.</p>;
  return (
    <ul className="divide-y rounded-xl border bg-card text-card-foreground">
      {result.items.map((item) => (
        <li key={item.id} className="px-6 py-4">
          <p className="font-medium">{item.name}</p>
          <p className="text-sm text-muted-foreground">{item.description}</p>
        </li>
      ))}
    </ul>
  );
}
