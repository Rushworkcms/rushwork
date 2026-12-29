import { createMDX } from "fumadocs-mdx/next";

const api = process.env.RUSHWORK_API_URL ?? "http://127.0.0.1:8000";

/** @type {import('next').NextConfig} */
const config = {
  poweredByHeader: false,
  // Its usual corner covers the account menu.
  devIndicators: { position: "bottom-right" },
  headers: async () => [
    {
      source: "/:path*",
      headers: [
        { key: "X-Content-Type-Options", value: "nosniff" },
        { key: "Referrer-Policy", value: "no-referrer" },
        { key: "Cross-Origin-Opener-Policy", value: "same-origin" },
        { key: "Permissions-Policy", value: "camera=(), geolocation=(), microphone=(), payment=(), usb=()" },
      ],
    },
  ],
  // Development only. In production Caddy sends these addresses to the API.
  rewrites: async () =>
    process.env.NODE_ENV === "development"
      ? ["/api/v1/:path*", "/delivery/:path*"].map((source) => ({ source, destination: api + source }))
      : [],
};

// Reads the pages in content/docs for src/lib/docs.js.
export default createMDX({ configPath: "source.config.mjs", macro: { include: ["src/lib/docs.js"] } })(config);
