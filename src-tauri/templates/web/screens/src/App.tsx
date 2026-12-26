import { useEffect, useSyncExternalStore } from "react";
import { project } from "@/project";
import { routes } from "@/routes";

// The address of a page comes after `#`, so any static server can open it. Other anchors, such as
// `#precos`, stay in the page that is open.
let address = "/";

function readAddress() {
  const { hash } = window.location;
  if (hash === "" || hash.startsWith("#/")) address = hash.slice(1) || "/";
  return address;
}

function onAddressChange(update: () => void) {
  window.addEventListener("hashchange", update);
  return () => window.removeEventListener("hashchange", update);
}

export default function App() {
  const current = useSyncExternalStore(onAddressChange, readAddress);
  useEffect(() => window.scrollTo(0, 0), [current]);
  const route = routes.find(({ path }) => path === current);
  return route ? <route.Page /> : <PageList />;
}

function PageList() {
  return (
    <main className="mx-auto flex min-h-screen max-w-3xl flex-col gap-10 px-6 py-16">
      <header>
        <p className="text-sm">{project.designSystem}</p>
        <h1 className="mt-1 text-4xl font-bold tracking-tight break-words">{project.name}</h1>
      </header>
      <nav aria-label="Páginas">
        <ul className="flex flex-col gap-3">
          {routes.map(({ path, name }) => (
            <li key={path}>
              <a href={`#${path}`} className="flex justify-between gap-6 rounded-xl border px-6 py-4 hover:underline">
                <span className="min-w-0 font-medium break-words">{name}</span>
                <code className="shrink-0 text-sm">{path}</code>
              </a>
            </li>
          ))}
        </ul>
      </nav>
      <p className="border-l-4 border-brand pl-4">
        Os endereços ficam em <code>src/routes.ts</code>. Para abrir o app direto em uma página,
        troque esta lista em <code>src/App.tsx</code>.
      </p>
    </main>
  );
}
