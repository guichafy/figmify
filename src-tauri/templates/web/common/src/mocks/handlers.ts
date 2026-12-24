import type { ExampleItem } from "@/lib/exampleItems";

export interface MockRoute {
  /** In capitals, such as `GET`. */
  method: string;
  /** Exact path, without host or query. It answers for any host. */
  path: string;
  respond: () => { status: number; body: unknown };
}

const exampleItems: ExampleItem[] = [
  { id: 1, name: "Cadeira Aurora", description: "Madeira clara, com encosto curvo" },
  { id: 2, name: "Mesa Horizonte", description: "Tampo redondo para quatro pessoas" },
  { id: 3, name: "Estante Brisa", description: "Cinco prateleiras de altura regulável" },
];

/** Add new routes here, with fictional data, and describe them in `api/openapi.yaml`. */
export const routes: MockRoute[] = [
  { method: "GET", path: "/api/exemplo", respond: () => ({ status: 200, body: exampleItems }) },
];
