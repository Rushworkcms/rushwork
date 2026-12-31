import {
  ArchiveIcon,
  ArrowsLeftRightIcon,
  ArticleIcon,
  BrowserIcon,
  CalendarBlankIcon,
  ChecksIcon,
  CodeIcon,
  FolderSimpleIcon,
  GaugeIcon,
  GlobeIcon,
  ImagesIcon,
  KeyIcon,
  LockIcon,
  ProhibitIcon,
  PuzzlePieceIcon,
  StackIcon,
  TextColumnsIcon,
  TranslateIcon,
  UsersIcon,
  WarningIcon,
  WebhooksLogoIcon,
} from "@phosphor-icons/react/ssr";

import { When } from "@/components/ui/when";

const LOOK = "text-warning";

// The fixed words of the server.
const ACTIONS = {
  "project.created": [FolderSimpleIcon, "Project created"],
  "project.renamed": [FolderSimpleIcon, "Project renamed"],
  "project.described": [FolderSimpleIcon, "Description changed"],
  "project.archived": [FolderSimpleIcon, "Project archived"],
  "project.reopened": [FolderSimpleIcon, "Project reopened"],
  "project.suspended": [WarningIcon, "Project suspended by the server owner", LOOK],
  "project.opened": [FolderSimpleIcon, "Project opened again by the server owner"],
  "project.limits_changed": [GaugeIcon, "Limits changed by the server owner"],
  "project.deleted": [WarningIcon, "Project deleted", LOOK],
  "project.restored": [FolderSimpleIcon, "Project restored"],
  "settings.website_changed": [BrowserIcon, "Website defaults changed"],
  "settings.content_changed": [TextColumnsIcon, "Content defaults changed"],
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
  "website.changed": [BrowserIcon, "Website changed"],
  "website.moved_production_to_staging": [BrowserIcon, "Website moved from production to staging"],
  "website.moved_production_to_development": [BrowserIcon, "Website moved from production to development"],
  "website.moved_staging_to_production": [BrowserIcon, "Website moved from staging to production"],
  "website.moved_staging_to_development": [BrowserIcon, "Website moved from staging to development"],
  "website.moved_development_to_production": [BrowserIcon, "Website moved from development to production"],
  "website.moved_development_to_staging": [BrowserIcon, "Website moved from development to staging"],
  "website.removed": [BrowserIcon, "Website removed"],
  "key.created": [CodeIcon, "API key created"],
  "key.replaced": [CodeIcon, "API key replaced"],
  "key.limits_changed": [CodeIcon, "Limits of an API key changed"],
  "key.revoked": [CodeIcon, "API key revoked"],
  "key.revoked_used": [WarningIcon, "Someone tried a revoked API key", LOOK],
  "key.address_refused": [WarningIcon, "An API key came from a network that is not allowed", LOOK],
  "language.added": [TranslateIcon, "Language added"],
  "language.removed": [TranslateIcon, "Language removed"],
  "type.created": [TextColumnsIcon, "Content type created"],
  "type.changed": [TextColumnsIcon, "Settings of a content type changed"],
  "type.deleted": [TextColumnsIcon, "Content type deleted"],
  "type.draft_saved": [TextColumnsIcon, "Draft of a content type saved"],
  "type.draft_discarded": [TextColumnsIcon, "Draft of a content type discarded"],
  "type.published": [TextColumnsIcon, "Content type published"],
  "type.archived": [ArchiveIcon, "Content type archived"],
  "type.reopened": [TextColumnsIcon, "Content type reopened"],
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
  "release.started": [ArrowsLeftRightIcon, "Release started"],
  "release.finished": [ArrowsLeftRightIcon, "Release finished"],
  "release.failed": [WarningIcon, "Release failed, nothing changed", LOOK],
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
  "media.changed": [ImagesIcon, "File details changed"],
  "media.moved": [ImagesIcon, "File moved to another folder"],
  "media.replaced": [ImagesIcon, "File replaced"],
  "media.version_restored": [ImagesIcon, "Earlier version of a file restored"],
  "media.version_erased": [ImagesIcon, "Earlier version of a file erased"],
  "media.made_public": [GlobeIcon, "File made public"],
  "media.made_private": [LockIcon, "File made private"],
  "media.infected": [WarningIcon, "Virus found in a file, and nobody gets it any more", LOOK],
  "media.deleted": [ImagesIcon, "File moved to the trash"],
  "media.restored": [ImagesIcon, "File restored from the trash"],
  "media.erased": [ImagesIcon, "File erased for good"],
  "media_folder.created": [FolderSimpleIcon, "Folder for files created"],
  "media_folder.changed": [FolderSimpleIcon, "Folder for files renamed or moved"],
  "media_folder.deleted": [FolderSimpleIcon, "Folder for files deleted"],
  "access.denied": [ProhibitIcon, "Refused: the role does not include it", LOOK],
};

/** `[Icon, words, color]` of one action. */
export function eventLook(action) {
  const [Icon, words, color = "text-muted"] = ACTIONS[action] ?? [FolderSimpleIcon, "Project changed"];
  return [Icon, words, color];
}

/** A few events, the newest first. */
export function EventList({ events }) {
  return (
    <ul className="divide-y">
      {events.map(({ id, at, action, who }) => {
        const [Icon, words, color] = eventLook(action);
        return (
          <li key={id} className="flex gap-3 py-2.5 first:pt-0 last:pb-0">
            <Icon size={16} className={`mt-[3px] shrink-0 ${color}`} aria-hidden="true" />
            <div className="flex min-w-0 flex-1 justify-between gap-x-6 max-md:flex-col">
              <p className="min-w-0 wrap-anywhere">
                {words}
                {who && <span className="text-muted">. {who}</span>}
              </p>
              <span className="shrink-0 text-sm leading-[21px] text-muted">
                <When at={at} />
              </span>
            </div>
          </li>
        );
      })}
    </ul>
  );
}
