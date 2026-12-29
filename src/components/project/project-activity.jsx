import Link from "next/link";
import {
  ArticleIcon,
  BrowserIcon,
  CalendarBlankIcon,
  ChecksIcon,
  CodeIcon,
  FolderSimpleIcon,
  ImagesIcon,
  KeyIcon,
  ProhibitIcon,
  PuzzlePieceIcon,
  StackIcon,
  TextColumnsIcon,
  TranslateIcon,
  UsersIcon,
  WarningIcon,
  WebhooksLogoIcon,
} from "@phosphor-icons/react/ssr";

import { PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { When } from "@/components/ui/when";

const LOOK = "text-warning";

// The fixed words of the server.
const ACTIONS = {
  "project.created": [FolderSimpleIcon, "Project created"],
  "project.renamed": [FolderSimpleIcon, "Project renamed"],
  "project.archived": [FolderSimpleIcon, "Project archived"],
  "project.reopened": [FolderSimpleIcon, "Project reopened"],
  "project.suspended": [WarningIcon, "Project suspended by the server owner", LOOK],
  "project.opened": [FolderSimpleIcon, "Project opened again by the server owner"],
  "project.deleted": [WarningIcon, "Project deleted", LOOK],
  "project.restored": [FolderSimpleIcon, "Project restored"],
  "member.invited": [UsersIcon, "Someone was invited"],
  "member.joined": [UsersIcon, "Someone joined"],
  "member.left": [UsersIcon, "Someone left"],
  "member.removed": [UsersIcon, "Someone was removed"],
  "member.role_changed": [UsersIcon, "Someone got another role"],
  "invitation.cancelled": [UsersIcon, "Invitation cancelled"],
  "invitation.declined": [UsersIcon, "Invitation declined"],
  "role.created": [KeyIcon, "Role created"],
  "role.changed": [KeyIcon, "Role changed"],
  "role.deleted": [KeyIcon, "Role removed"],
  "environment.added": [StackIcon, "Staging added"],
  "environment.changed": [StackIcon, "Website for previews changed"],
  "environment.archived": [StackIcon, "Staging archived"],
  "environment.reopened": [StackIcon, "Staging reopened"],
  "website.added": [BrowserIcon, "Website added"],
  "website.verified": [BrowserIcon, "Website verified"],
  "website.record_missing": [WarningIcon, "DNS record of a website not found", LOOK],
  "website.ownership_ended": [WarningIcon, "Website lost its access", LOOK],
  "website.removed": [BrowserIcon, "Website removed"],
  "key.created": [CodeIcon, "API key created"],
  "key.replaced": [CodeIcon, "API key replaced"],
  "key.revoked": [CodeIcon, "API key revoked"],
  "key.revoked_used": [WarningIcon, "Someone tried a revoked API key", LOOK],
  "language.added": [TranslateIcon, "Language added"],
  "language.removed": [TranslateIcon, "Language removed"],
  "type.created": [TextColumnsIcon, "Content type created"],
  "type.changed": [TextColumnsIcon, "Content type renamed"],
  "type.deleted": [TextColumnsIcon, "Content type deleted"],
  "field.added": [TextColumnsIcon, "Field added"],
  "field.changed": [TextColumnsIcon, "Field changed"],
  "field.retired": [TextColumnsIcon, "Field retired"],
  "field.restored": [TextColumnsIcon, "Field brought back"],
  "entry.created": [ArticleIcon, "Entry created"],
  "entry.published": [ArticleIcon, "Entry published"],
  "entry.unpublished": [ArticleIcon, "Entry taken offline"],
  "entry.deleted": [ArticleIcon, "Entry deleted"],
  "entry.restored": [ArticleIcon, "Entry restored"],
  "entry.erased": [ArticleIcon, "Deleted entry erased after 30 days"],
  "review.asked": [ChecksIcon, "Review asked for"],
  "review.decided": [ChecksIcon, "Version reviewed"],
  "plan.made": [CalendarBlankIcon, "Change planned"],
  "plan.cancelled": [CalendarBlankIcon, "Plan cancelled"],
  "plan.failed": [WarningIcon, "Planned change did not happen", LOOK],
  "webhook.added": [WebhooksLogoIcon, "Webhook added"],
  "webhook.changed": [WebhooksLogoIcon, "Webhook changed"],
  "webhook.secret_renewed": [WebhooksLogoIcon, "New secret for a webhook"],
  "webhook.switched_off": [WarningIcon, "Webhook switched off, because it kept failing", LOOK],
  "webhook.deleted": [WebhooksLogoIcon, "Webhook deleted"],
  "app.added": [PuzzlePieceIcon, "App added"],
  "app.changed": [PuzzlePieceIcon, "App changed"],
  "app.token_renewed": [PuzzlePieceIcon, "New token for an app"],
  "app.removed": [PuzzlePieceIcon, "App removed"],
  "media.uploaded": [ImagesIcon, "File uploaded"],
  "media.deleted": [ImagesIcon, "File deleted"],
  "access.denied": [ProhibitIcon, "Refused: the role does not include it", LOOK],
};

const COLUMNS = [
  { name: "What happened", width: "w-[44%] @max-3xl:w-auto" },
  { name: "Who", wide: true },
  { name: "Device", wide: true },
  { name: "When" },
];

export function ProjectActivity({ base, events, more, later }) {
  return (
    <>
      <PageHeader
        title="Activity"
        description="Changes to this project and refused tries. Nobody can edit this list."
      />
      <Section>
        {events.length ? (
          <DataTable
            label="Activity"
            columns={COLUMNS}
            rows={events.map(({ id, at, action, who, device }) => {
              const [Icon, words, color = "text-muted"] = ACTIONS[action] ?? [FolderSimpleIcon, "Project changed"];
              const name = who ?? "Rushwork";
              return {
                id,
                cells: [
                  <div key="what" className="flex items-start gap-2.5">
                    <Icon size={16} className={`mt-[3px] shrink-0 ${color}`} aria-hidden="true" />
                    <span>
                      <span className="block font-medium">{words}</span>
                      <NarrowOnly>
                        {name}
                        {who && `, ${device}`}
                      </NarrowOnly>
                    </span>
                  </div>,
                  <span key="who" className="wrap-anywhere">
                    {name}
                  </span>,
                  who ? device : "",
                  <span key="when" className="text-muted">
                    <When at={at} />
                  </span>,
                ],
              };
            })}
          />
        ) : (
          <p className="px-4 py-6 text-muted md:px-8">There is nothing older than this.</p>
        )}
      </Section>
      {(more || later) && (
        <nav aria-label="Pages" className="flex flex-wrap gap-3 px-4 py-5 md:px-8">
          {later && (
            <Button asChild>
              <Link href={`${base}/activity`}>Newest</Link>
            </Button>
          )}
          {more && (
            <Button asChild>
              <Link href={`${base}/activity?before=${events.at(-1).id}`}>Older</Link>
            </Button>
          )}
        </nav>
      )}
    </>
  );
}
