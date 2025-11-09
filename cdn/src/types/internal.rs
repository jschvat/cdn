use diesel::prelude::*;

#[derive(AsChangeset, Default, Clone)]
#[diesel(table_name = crate::schema::files)]
pub struct FileChanges<'a> {
    pub(crate) filename: Option<&'a str>,
    pub(crate) visibility: Option<i16>,
}
