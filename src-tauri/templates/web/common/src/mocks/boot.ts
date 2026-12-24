// Loaded by dev-mocks.ts, before the app and only in development. App code must not import it.
import { BatchInterceptor } from "@mswjs/interceptors";
import browserInterceptors from "@mswjs/interceptors/presets/browser";
import { routes } from "./handlers";
import { shouldMock } from "./match";

const interceptor = new BatchInterceptor({ name: "mocks", interceptors: browserInterceptors });

interceptor.on("request", ({ request, controller }) => {
  const url = new URL(request.url);
  // Not `location.origin`, which is "null" when a component is previewed alone in an iframe.
  if (!shouldMock(url, window.origin)) return;

  const route = routes.find(({ method, path }) => method === request.method && path === url.pathname);
  if (!route) {
    const error = `Sem resposta de exemplo para ${request.method} ${url.pathname}`;
    console.error(error);
    controller.respondWith(Response.json({ error }, { status: 501 }));
    return;
  }

  const { status, body } = route.respond();
  // Browsers refuse a body, even null, in a 204 response.
  const empty = status === 204 || body === undefined;
  controller.respondWith(empty ? new Response(null, { status }) : Response.json(body, { status }));
});

// Keep this module free of top-level await: the browser would not wait for it before running the app.
if (import.meta.env.VITE_API_MODE !== "real") interceptor.apply();
