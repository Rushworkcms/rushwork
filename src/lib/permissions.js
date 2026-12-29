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
      ["websites.manage", "Add, check and remove websites"],
      ["environments.manage", "Add and archive environments"],
      ["keys.read", "See API keys, never the key itself"],
      ["keys.manage", "Create, replace and revoke API keys"],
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
      ["types.manage", "Change content types and fields"],
      ["content.read", "Read content"],
      ["content.create", "Write new content"],
      ["content.update", "Change content"],
      ["content.review", "Approve content in review"],
      ["content.publish", "Publish and unpublish content"],
      ["content.delete", "Delete content"],
    ],
  },
  {
    name: "Media",
    text: "Pictures and files.",
    items: [
      ["media.upload", "Upload and describe files"],
      ["media.delete", "Delete files"],
    ],
  },
];
