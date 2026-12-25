import type { Plugin } from "vite";

const LOAD_ERROR =
  "As respostas de exemplo não carregaram, e as chamadas à API vão para a rede. " +
  "Confira os arquivos em src/mocks/ e recarregue a página.";

/** Runs `src/mocks/boot.ts` before the app. It is injected so that pages without `src/main.tsx` get it too. */
export function devMocks(): Plugin {
  let base = "/";
  return {
    name: "dev-mocks",
    apply: "serve",
    // Vite's scanner does not see an injected script. Finding these packages late could make them
    // fail to load, and the page would run without mocks.
    config: () => ({
      optimizeDeps: { include: ["@mswjs/interceptors", "@mswjs/interceptors/presets/browser"] },
    }),
    configResolved(config) {
      base = config.base;
    },
    transformIndexHtml: () => [
      {
        tag: "script",
        attrs: {
          type: "module",
          src: `${base}src/mocks/boot.ts`,
          onerror: `console.error(${JSON.stringify(LOAD_ERROR)})`,
        },
        injectTo: "head-prepend",
      },
    ],
  };
}
