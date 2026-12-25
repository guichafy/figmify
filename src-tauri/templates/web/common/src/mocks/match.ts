/** Calls to the API and to other hosts get example data. The rest, such as Vite's own files, goes through. */
export function shouldMock(url: URL, origin: string): boolean {
  if (url.protocol !== "http:" && url.protocol !== "https:") return false;
  return url.origin !== origin || url.pathname === "/api" || url.pathname.startsWith("/api/");
}
