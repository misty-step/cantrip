//! Change only the requested values. A multiline prompt can itself contain
//! TOML assignments or headers, so never infer table boundaries from lines.

use color_eyre::eyre::{Result, eyre};
use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

pub(super) fn parse(source: &str) -> Result<DocumentMut> {
    source
        .parse()
        .map_err(|_| eyre!("Invalid Cantrip configuration."))
}

pub(super) fn section<'a>(
    parent: &'a mut dyn TableLike,
    name: &str,
) -> Result<&'a mut dyn TableLike> {
    if !parent.contains_key(name) {
        // Insert through TableLike so an inline parent gets an inline child.
        parent.insert(name, Item::Table(Table::new()));
    }
    parent
        .get_mut(name)
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| eyre!("Invalid configuration section."))
}

pub(super) fn put(table: &mut dyn TableLike, key: &str, value: impl Into<Value>) {
    let mut value = value.into();
    if let Some(old) = table.get_mut(key).and_then(Item::as_value_mut) {
        *value.decor_mut() = old.decor().clone();
        *old = value;
    } else {
        table.insert(key, Item::Value(value));
    }
}

pub(super) fn set(source: &str, name: &str, key: &str, value: impl Into<Value>) -> Result<String> {
    let mut doc = parse(source)?;
    put(section(doc.as_table_mut(), name)?, key, value);
    Ok(doc.to_string())
}
