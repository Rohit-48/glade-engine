//! Reads RON, and splits a struct into its fields without knowing their types.

use std::{collections::BTreeMap, fmt};

use ron::extensions::Extensions;
use ron::value::RawValue;
use serde::de::{Deserialize, DeserializeOwned, Deserializer, MapAccess, Visitor};

/// Optional values can be written without `Some(..)` around them.
pub fn parse<T: DeserializeOwned>(text: &str) -> ron::error::SpannedResult<T> {
    ron::Options::default()
        .with_default_extension(Extensions::IMPLICIT_SOME)
        .from_str(text)
}

/// The fields of `(name: value, ..)`, each as the text it was written as. `ron::Value` could hold
/// them too, but it forgets the names of enum variants.
pub struct Fields(pub BTreeMap<String, Box<RawValue>>);

impl<'de> Deserialize<'de> for Fields {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct FieldVisitor;

        impl<'de> Visitor<'de> for FieldVisitor {
            type Value = Fields;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("named values in brackets")
            }

            /// `()` has no fields.
            fn visit_unit<E>(self) -> Result<Fields, E> {
                Ok(Fields(BTreeMap::new()))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Fields, A::Error> {
                let mut fields = BTreeMap::new();
                while let Some(name) = map.next_key()? {
                    fields.insert(name, map.next_value()?);
                }
                Ok(Fields(fields))
            }
        }
        deserializer.deserialize_any(FieldVisitor)
    }
}

/// `patch` on top of `now`. Structs within structs are merged as well.
pub fn merge_all(now: &str, patch: &str) -> String {
    let (Ok(Fields(mut now)), Ok(Fields(patch))) = (parse(now), parse(patch)) else {
        return patch.to_owned();
    };
    let mut merged = BTreeMap::new();
    for (name, value) in patch {
        let value = value.get_ron().trim();
        let value = match now.remove(&name) {
            Some(old) => merge_all(old.get_ron(), value),
            None => value.to_owned(),
        };
        merged.insert(name, value);
    }
    for (name, value) in now {
        merged.insert(name, value.get_ron().trim().to_owned());
    }
    to_text(merged)
}

/// The smallest patch that turns `before` into `now`. None if they are the same.
pub fn patch_between(before: &str, now: &str) -> Option<String> {
    if before.trim() == now.trim() {
        return None;
    }
    let (Ok(Fields(mut before)), Ok(Fields(now))) = (parse(before), parse(now)) else {
        return Some(now.trim().to_owned());
    };
    let mut changed = BTreeMap::new();
    for (name, value) in now {
        let value = value.get_ron().trim();
        let patch = match before.remove(&name) {
            Some(old) => patch_between(old.get_ron(), value),
            None => Some(value.to_owned()),
        };
        changed.extend(patch.map(|patch| (name, patch)));
    }
    (!changed.is_empty()).then(|| to_text(changed))
}

fn to_text(fields: BTreeMap<String, String>) -> String {
    let fields: Vec<_> = fields
        .into_iter()
        .map(|(name, value)| format!("{name}: {value}"))
        .collect();
    format!("({})", fields.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_between_two_values_leads_from_one_to_the_other() {
        let before = "(a: 1.0, b: (c: \"x\", d: [1, 2]), e: 3)";
        let now = "(a: 1.0, b: (c: \"y\", d: [1, 2]), e: 4)";
        let patch = patch_between(before, now).unwrap();
        assert_eq!(patch, "(b: (c: \"y\"), e: 4)");
        assert_eq!(merge_all(before, &patch), now);
        assert_eq!(patch_between(now, now), None);
    }

    #[test]
    fn fields_keep_their_text() {
        let Fields(fields) =
            ron::from_str("(a: Some(Red), /* why */ b: (1, 2), c: \"x, y)\")").unwrap();
        let text: Vec<_> = fields.values().map(|v| v.get_ron().trim()).collect();
        assert_eq!(text, ["Some(Red)", "(1, 2)", "\"x, y)\""]);
        assert!(ron::from_str::<Fields>("()").unwrap().0.is_empty());
        assert!(ron::from_str::<Fields>("[1]").is_err());
    }

    #[test]
    fn some_can_be_left_out() {
        let parsed: Vec<Option<i32>> = parse("[1, Some(2), None]").unwrap();
        assert_eq!(parsed, [Some(1), Some(2), None]);
    }
}
