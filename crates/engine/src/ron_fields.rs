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

#[cfg(test)]
mod tests {
    use super::*;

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
