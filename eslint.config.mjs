import next from "eslint-config-next/core-web-vitals";

// DESIGN.md sections 2.1 to 2.6. The theme in globals.css already removes the shadow, blur and radius scales.
const banned =
  "/(^|[\\s:])(shadow-|drop-shadow|backdrop-|blur|bg-(linear|radial|conic|gradient)|rounded(?!-(md|none)))/";
const message = "DESIGN.md: no shadows, blur or gradients, and only rounded-md.";

const config = [
  { ignores: [".next/", ".agents/", ".claude/", "backend/"] },
  ...next,
  { files: ["src/**", "e2e/**"], rules: { "no-undef": "error", "react/jsx-no-undef": "error" } },
  {
    files: ["src/**"],
    rules: {
      // Uploaded pictures already have their sizes, and the server of the Studio never reads them.
      "@next/next/no-img-element": "off",
      "no-restricted-imports": [
        "error",
        {
          paths: ["lucide-react", "@radix-ui/react-icons", "sonner", "cmdk", "vaul"].map((name) => ({
            name,
            message: "Icons are Phosphor. There are no toasts, modals or drawers.",
          })),
          patterns: [
            {
              group: ["@/components/ui/{card,dialog,alert-dialog,sheet,drawer,sonner,toast}"],
              message: "DESIGN.md: no cards, modals, drawers or toasts.",
            },
          ],
        },
      ],
      "no-restricted-syntax": [
        "error",
        { selector: `Literal[value=${banned}]`, message },
        { selector: `TemplateElement[value.raw=${banned}]`, message },
      ],
    },
  },
];

export default config;
