//! Moves types and entries from one environment to another: all of them, or none.

pub mod check;
pub mod compare;
pub mod dto;
pub mod handlers;
pub mod run;
pub mod store;

use dto::Side;

use crate::{
    error::Error,
    modules::{
        projects::access::ProjectDb,
        websites::{dto::EnvironmentKind, handlers::open_environment},
    },
};

/// Where from and where to. Both are open, and they are two.
pub async fn sides(
    db: &mut ProjectDb,
    from: EnvironmentKind,
    to: EnvironmentKind,
) -> Result<(Side, Side), Error> {
    if from == to {
        return Err(Error::InvalidFields(vec![("from", "same")]));
    }
    let mut side = async |kind| {
        let id = open_environment(db, kind).await?;
        Ok::<_, Error>(Side { id, kind })
    };
    Ok((side(from).await?, side(to).await?))
}
