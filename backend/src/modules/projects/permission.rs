//! Code asks for one of these, never for a role by its name.

use serde::{Deserialize, Serialize};
use utoipa::{
    PartialSchema, ToSchema,
    openapi::{ObjectBuilder, RefOr, Schema, Type},
};

macro_rules! permissions {
    ($($name:ident = $word:literal,)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum Permission {
            $(#[serde(rename = $word)] $name,)+
        }

        // The derive cannot read a word that a macro passes on, and would describe the names of this file instead.
        impl PartialSchema for Permission {
            fn schema() -> RefOr<Schema> {
                let words = Self::ALL.iter().map(|one| one.name());
                ObjectBuilder::new().schema_type(Type::String).enum_values(Some(words)).into()
            }
        }
        impl ToSchema for Permission {}

        impl Permission {
            pub const ALL: &[Self] = &[$(Self::$name),+];

            pub const fn name(self) -> &'static str {
                match self { $(Self::$name => $word,)+ }
            }

            /// `None` for a word that an older or newer version wrote.
            pub fn parse(word: &str) -> Option<Self> {
                match word { $($word => Some(Self::$name),)+ _ => None }
            }
        }
    };
}

permissions! {
    ProjectRead = "project.read",
    SettingsUpdate = "project.settings.update",
    MembersRead = "members.read",
    MembersInvite = "members.invite",
    MembersRemove = "members.remove",
    RolesManage = "roles.manage",
    WebsitesRead = "websites.read",
    WebsitesManage = "websites.manage",
    EnvironmentsManage = "environments.manage",
    KeysRead = "keys.read",
    KeysManage = "keys.manage",
    KeysManageProduction = "keys.manage_production",
    WebhooksManage = "webhooks.manage",
    AppsManage = "apps.manage",
    TypesManage = "types.manage",
    TypesPublish = "types.publish",
    ContentRead = "content.read",
    ContentCreate = "content.create",
    ContentUpdate = "content.update",
    ContentReview = "content.review",
    ContentPublish = "content.publish",
    ContentPublishProduction = "content.publish_production",
    ContentDelete = "content.delete",
    MediaUpload = "media.upload",
    MediaEdit = "media.edit",
    MediaReplace = "media.replace",
    MediaOpen = "media.open",
    MediaDelete = "media.delete",
}

use Permission::*;

impl Permission {
    /// Whoever can let others in, or change what they may do, needs two-step codes.
    pub const fn needs_two_step(self) -> bool {
        matches!(
            self,
            SettingsUpdate | MembersInvite | MembersRemove | RolesManage
        )
    }

    /// What an app can get. Letting people in, keys, settings and reviews stay with people.
    /// Where it may publish is a list of environments of its own, so the right for production is missing here.
    pub const fn fits_an_app(self) -> bool {
        matches!(
            self,
            ProjectRead
                | TypesManage
                | TypesPublish
                | ContentRead
                | ContentCreate
                | ContentUpdate
                | ContentPublish
                | ContentDelete
                | MediaUpload
                | MediaEdit
                | MediaReplace
                | MediaOpen
                | MediaDelete
        )
    }
}

pub struct StartingRole {
    pub name: &'static str,
    pub description: &'static str,
    pub owner: bool,
    pub permissions: &'static [Permission],
}

/// Copied into every new project, where all but the first can be changed.
pub const STARTING_ROLES: &[StartingRole] = &[
    StartingRole {
        name: "Owner",
        description: "Runs the project, its people and its ownership.",
        owner: true,
        permissions: &[],
    },
    StartingRole {
        name: "Admin",
        description: "Manages people, roles, websites and settings.",
        owner: false,
        permissions: Permission::ALL,
    },
    StartingRole {
        name: "Developer",
        description: "Builds content types, connects websites and manages keys.",
        owner: false,
        permissions: &[
            ProjectRead,
            MembersRead,
            WebsitesRead,
            WebsitesManage,
            EnvironmentsManage,
            KeysRead,
            KeysManage,
            KeysManageProduction,
            WebhooksManage,
            AppsManage,
            TypesManage,
            TypesPublish,
            ContentRead,
        ],
    },
    StartingRole {
        name: "Editor",
        description: "Writes and publishes content.",
        owner: false,
        permissions: &[
            ProjectRead,
            MembersRead,
            ContentRead,
            ContentCreate,
            ContentUpdate,
            ContentReview,
            ContentPublish,
            ContentPublishProduction,
            MediaUpload,
            MediaEdit,
            MediaReplace,
            MediaOpen,
        ],
    },
    StartingRole {
        name: "Viewer",
        description: "Reads content.",
        owner: false,
        permissions: &[ProjectRead, ContentRead],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_survives_the_trip_and_fits_the_database() {
        for permission in Permission::ALL {
            let word = permission.name();
            assert_eq!(Permission::parse(word), Some(*permission));
            assert_eq!(serde_json::json!(permission), word);
            assert!(
                word.chars()
                    .all(|letter| letter.is_ascii_lowercase() || "._".contains(letter))
            );
        }
        assert_eq!(Permission::parse("project.own"), None);
    }

    #[test]
    fn a_starting_role_that_can_change_nothing_needs_no_codes() {
        let needs = |name: &str| {
            let role = STARTING_ROLES
                .iter()
                .find(|role| role.name == name)
                .unwrap();
            role.permissions
                .iter()
                .any(|permission| permission.needs_two_step())
        };
        assert!(needs("Admin"));
        assert!(!needs("Developer") && !needs("Editor") && !needs("Viewer"));
    }
}
