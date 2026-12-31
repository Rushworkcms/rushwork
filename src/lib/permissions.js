/** The words for each permission, in the groups of the role page. The server owns the list and decides. */
export const PERMISSION_GROUPS = [
  {
    name: "Project",
    text: "The project itself.",
    items: [
      ["project.read", "Open the project"],
      ["project.settings.update", "Change project settings and read its activity"],
    ],
  },
  {
    name: "Delivery",
    text: "Who can read content from outside.",
    items: [
      ["websites.read", "See websites"],
      ["websites.manage", "Add, check, move and remove websites"],
      ["environments.manage", "Add and archive environments"],
      ["keys.read", "See API keys, never the key itself"],
      ["keys.manage", "Create, limit, replace and revoke API keys"],
      ["keys.manage_production", "Do the same for keys of production"],
      ["webhooks.manage", "Add, change and delete webhooks"],
      ["apps.manage", "Add, change and remove apps, with at most the own permissions"],
    ],
  },
  {
    name: "People",
    text: "Members, invitations and roles. Whoever can change these or the project settings needs two-step codes.",
    items: [
      ["members.read", "See who is in the project"],
      ["members.invite", "Invite people"],
      ["members.remove", "Remove people"],
      ["roles.manage", "Create, change and give roles"],
    ],
  },
  {
    name: "Content",
    text: "What is written, and when it goes live.",
    items: [
      ["types.manage", "Prepare content types and fields, and read how entries are built"],
      ["types.publish", "Publish content types, and move them with a release"],
      ["content.read", "Read content"],
      ["content.create", "Write new content"],
      ["content.update", "Change content"],
      ["content.review", "Approve content in review"],
      ["content.publish", "Publish and unpublish content"],
      ["content.publish_production", "Do the same in production"],
      ["content.delete", "Delete content"],
    ],
  },
  {
    name: "Media",
    text: "Pictures and files.",
    items: [
      ["media.upload", "Upload files"],
      ["media.edit", "Describe files, tag them and put them into folders"],
      ["media.replace", "Replace what a file holds, and restore earlier versions"],
      ["media.open", "Make files public or private. Publishing does this without it"],
      ["media.delete", "Move files to the trash, restore and erase them"],
    ],
  },
];

const may = (project, permission) => project.state === "active" && project.permissions.includes(permission);

// Production asks for a second right. The server decides. This only leaves out what it would refuse.
export const mayPublishTo = (project, kind) =>
  may(project, "content.publish") && (kind !== "production" || may(project, "content.publish_production"));
/** Whoever only prepares a type sees what it would do, and somebody else publishes it. */
export const mayPublishTypes = (project) => may(project, "types.manage") && may(project, "types.publish");
/** What may move there with a release. Development has no types of its own. */
export function mayRelease(project, kind) {
  const publishes = mayPublishTo(project, kind);
  const reads = may(project, "content.read");
  return {
    entries: reads && publishes,
    types: reads && kind !== "development" && mayPublishTypes(project) && (kind !== "production" || publishes),
  };
}
/** Whether there is any place that this person may release to. */
export const mayReleaseAnywhere = (project) =>
  project.environments.some(({ kind, archived_at }) => {
    const { entries, types } = mayRelease(project, kind);
    return !archived_at && (entries || types);
  });
export const mayManageKeysOf = (project, kind) =>
  may(project, "keys.manage") && (kind !== "production" || may(project, "keys.manage_production"));

/** Rights that count only together with another one. */
export const NEEDS = {
  "keys.manage_production": "keys.manage",
  "content.publish_production": "content.publish",
  "types.publish": "types.manage",
};
