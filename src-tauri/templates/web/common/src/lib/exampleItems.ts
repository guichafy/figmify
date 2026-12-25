import { useEffect, useState } from "react";

/** `ExampleItem` in `api/openapi.yaml`. */
export interface ExampleItem {
  id: number;
  name: string;
  description: string;
}

export type ExampleItems =
  | { status: "loading" }
  | { status: "error" }
  | { status: "ready"; items: ExampleItem[] };

async function fetchExampleItems(): Promise<ExampleItem[]> {
  // A relative address has nothing to resolve against when a component is previewed alone in an iframe.
  const response = await fetch(`${window.origin}/api/exemplo`);
  if (!response.ok) throw new Error(`GET /api/exemplo: ${response.status}`);
  const items: unknown = await response.json();
  if (!Array.isArray(items)) throw new Error("GET /api/exemplo: a resposta não é uma lista");
  return items;
}

export function useExampleItems(): ExampleItems {
  const [state, setState] = useState<ExampleItems>({ status: "loading" });
  useEffect(() => {
    let mounted = true;
    fetchExampleItems().then(
      (items) => {
        if (mounted) setState({ status: "ready", items });
      },
      (error) => {
        if (!mounted) return;
        console.error(error);
        setState({ status: "error" });
      },
    );
    return () => {
      mounted = false;
    };
  }, []);
  return state;
}
