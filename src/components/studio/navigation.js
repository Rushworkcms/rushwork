import {
  ArrowsLeftRightIcon,
  ArticleIcon,
  BrowserIcon,
  CalendarBlankIcon,
  ClockCounterClockwiseIcon,
  CodeIcon,
  DevicesIcon,
  EnvelopeSimpleIcon,
  FolderSimpleIcon,
  FoldersIcon,
  GaugeIcon,
  GearSixIcon,
  ImagesIcon,
  KeyIcon,
  LockIcon,
  PaintBrushIcon,
  PulseIcon,
  PuzzlePieceIcon,
  SquaresFourIcon,
  StackIcon,
  TextColumnsIcon,
  TranslateIcon,
  UserCircleIcon,
  UsersIcon,
  WebhooksLogoIcon,
} from "@phosphor-icons/react";

/** `also` are the addresses of its other parts, which are not below `href`. */
const page = (href, name, icon, also = []) => ({ href, name, icon, also });

/** Leaves out what a person may not open, and groups that are empty then. A page is listed only once it exists. */
const only = (groups) =>
  groups.map(({ name, pages }) => ({ name, pages: pages.filter(Boolean) })).filter(({ pages }) => pages.length > 0);

const installation = (person) => ({
  name: "Installation",
  pages: [
    person.installation_owner && page("/installation/projects", "Server projects", FoldersIcon),
    person.installation_owner && page("/installation/sign-in-page", "Sign-in page", PaintBrushIcon),
    page("/status", "Status", PulseIcon),
  ],
});

export const topNavigation = (person) =>
  only([
    { pages: [page("/projects", "Projects", FolderSimpleIcon)] },
    installation(person),
    {
      name: "Your account",
      pages: [
        page("/account/profile", "Profile", UserCircleIcon),
        page("/account/security", "Security", LockIcon),
        page("/account/devices", "Devices", DevicesIcon),
        page("/account/activity", "Security activity", ClockCounterClockwiseIcon),
      ],
    },
  ]);

export function projectNavigation({ slug, permissions, owner }) {
  const at = (path) => `/projects/${slug}${path}`;
  const may = (permission) => permissions.includes(permission);
  return only([
    { pages: [page(at(""), "Overview", SquaresFourIcon)] },
    {
      name: "Content",
      pages: [
        may("content.read") && page(at("/content"), "Content", ArticleIcon),
        may("content.read") && page(at("/plans"), "Planned", CalendarBlankIcon),
        may("content.read") && page(at("/media"), "Media", ImagesIcon),
        may("types.manage") && page(at("/types"), "Content types", TextColumnsIcon),
        may("types.manage") && page(at("/languages"), "Languages", TranslateIcon),
      ],
    },
    {
      name: "Delivery",
      pages: [
        may("websites.read") && page(at("/websites"), "Websites", BrowserIcon),
        may("websites.read") && page(at("/environments"), "Environments", StackIcon),
        may("content.read") && page(at("/releases"), "Releases", ArrowsLeftRightIcon),
        (may("keys.read") || may("content.read")) && page(at("/api"), "API", CodeIcon, [at("/keys"), at("/explorer")]),
        may("webhooks.manage") && page(at("/webhooks"), "Webhooks", WebhooksLogoIcon),
        may("apps.manage") && page(at("/apps"), "Apps", PuzzlePieceIcon),
      ],
    },
    {
      name: "People",
      pages: [
        may("members.read") && page(at("/members"), "Members", UsersIcon),
        may("members.invite") && page(at("/invitations"), "Invitations", EnvelopeSimpleIcon),
        may("members.read") && page(at("/roles"), "Roles", KeyIcon),
      ],
    },
    {
      name: "Project",
      pages: [
        (owner || may("project.settings.update")) && page(at("/settings"), "Settings", GearSixIcon),
        may("project.read") && page(at("/usage"), "Usage", GaugeIcon),
        may("project.settings.update") && page(at("/activity"), "Activity", ClockCounterClockwiseIcon),
      ],
    },
  ]);
}

/** The listed page that a path belongs to. The longest match wins, because every page is below the overview. */
export const currentPage = (groups, path) =>
  groups
    .flatMap(({ pages }) => pages.flatMap((page) => [page.href, ...page.also].map((href) => ({ href, page }))))
    .filter(({ href }) => path === href || path.startsWith(`${href}/`))
    .sort((a, b) => b.href.length - a.href.length)[0]?.page;
