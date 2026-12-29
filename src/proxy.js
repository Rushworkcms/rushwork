import { NextResponse } from "next/server";

// The exact text style="outline:none", which Radix writes into the HTML of its groups. No other inline style is allowed.
const OUTLINE_NONE = "sha256-MtxTLcyxVEJFNLEIqbVTaqR4WWr0+lYSZ78AzGmNsuA=";

// Where uploads go and files are read from. Only the origins, so a wrong value cannot add another rule.
const MEDIA = (
  process.env.RUSHWORK_MEDIA_ORIGINS ?? (process.env.NODE_ENV === "development" ? "http://127.0.0.1:8333" : "")
)
  .split(/\s+/)
  .filter(Boolean)
  .map((address) => ` ${new URL(address).origin}`)
  .join("");

// The one page that shows a website of the project in a frame. The website cannot reach the Studio from there.
const PREVIEW = /^\/projects\/[^/]+\/content\/[^/]+\/preview$/;

// Gives every page a new random value that its own scripts and styles must carry.
// This is not a place for access rules. The Rust server decides those.
export function proxy(request) {
  const nonce = btoa(crypto.randomUUID());
  const development = process.env.NODE_ENV === "development";
  const policy = [
    "default-src 'none'",
    `script-src 'self' 'nonce-${nonce}' 'strict-dynamic'${development ? " 'unsafe-eval'" : ""}`,
    `style-src 'self' ${development ? "'unsafe-inline'" : `'nonce-${nonce}'`}`,
    ...(development ? [] : [`style-src-attr 'unsafe-hashes' '${OUTLINE_NONE}'`]),
    `img-src 'self' data:${MEDIA}`,
    ...(MEDIA ? [`media-src${MEDIA}`] : []),
    "font-src 'self'",
    `connect-src 'self'${MEDIA}${development ? " ws:" : ""}`,
    ...(PREVIEW.test(request.nextUrl.pathname) ? ["frame-src https: http://localhost:*"] : []),
    "form-action 'self'",
    "base-uri 'none'",
    "frame-ancestors 'none'",
  ].join("; ");

  const headers = new Headers(request.headers);
  headers.set("x-nonce", nonce);
  // Lets the sign-in page send a person back to where their session ended.
  headers.set("x-path", request.nextUrl.pathname);
  headers.set("content-security-policy", policy);
  const response = NextResponse.next({ request: { headers } });
  response.headers.set("content-security-policy", policy);
  return response;
}

export const config = { matcher: "/((?!api/|_next/static|_next/image|icon.svg).*)" };
