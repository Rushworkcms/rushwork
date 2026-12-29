use crate::error::Error;

/// Collects every problem of a form, so a person can fix all of them at once.
#[derive(Default)]
pub struct Form(Vec<(&'static str, &'static str)>);

impl Form {
    pub fn read<T>(&mut self, field: &'static str, value: Result<T, &'static str>) -> Option<T> {
        value.map_err(|problem| self.0.push((field, problem))).ok()
    }

    pub fn refuse(self) -> Error {
        Error::InvalidFields(self.0)
    }
}
