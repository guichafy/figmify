// Loaded by dev-mocks.ts, before the app and only in development. App code must not import it.
// The interceptor comes first: if handlers.ts throws while it runs, calls still do not reach the network.
import { setRoutes } from "./interceptor";
import { routes } from "./handlers";

// Keep these modules free of top-level await: the browser would not wait for them before running the app.
setRoutes(routes);
