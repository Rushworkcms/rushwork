/** Only a path of this site, and "/" for anything else. "//evil.example" and "/\evil.example" would lead to another one. */
export function safePath(path) {
  const base = "http://studio.invalid";
  if (typeof path !== "string" || !path.startsWith("/") || !URL.canParse(path, base)) return "/";
  const url = new URL(path, base);
  return url.origin === base ? url.pathname + url.search : "/";
}
