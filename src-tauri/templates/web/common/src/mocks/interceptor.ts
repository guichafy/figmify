import { BatchInterceptor } from "@mswjs/interceptors";
import browserInterceptors from "@mswjs/interceptors/presets/browser";
import type { MockRoute } from "./handlers";
import { shouldMock } from "./match";

let routes: MockRoute[] = [];

export function setRoutes(next: MockRoute[]) {
  routes = next;
}

const interceptor = new BatchInterceptor({ name: "mocks", interceptors: browserInterceptors });

interceptor.on("request", ({ request, controller }) => {
  const url = new URL(request.url);
  // Not `location.origin`, which is "null" when a component is previewed alone in an iframe.
  if (!shouldMock(url, window.origin)) return;

  const call = `${request.method} ${url.pathname}`;
  const route = routes.find(({ method, path }) => method === request.method && path === url.pathname);
  if (!route) {
    const error = `Sem resposta de exemplo para ${call}`;
    console.error(error);
    controller.respondWith(Response.json({ error }, { status: 501 }));
    return;
  }
  controller.respondWith(answer(route, call));
});

function answer(route: MockRoute, call: string): Response {
  try {
    const { status, body } = route.respond();
    // Browsers refuse a body, even null, in a 204 response.
    const empty = status === 204 || body === undefined;
    return empty ? new Response(null, { status }) : Response.json(body, { status });
  } catch (cause) {
    const error = `A resposta de exemplo para ${call} falhou`;
    console.error(error, cause);
    return Response.json({ error }, { status: 500 });
  }
}

if (import.meta.env.VITE_API_MODE !== "real") interceptor.apply();
