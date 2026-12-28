//! Detect ambiguity while decoding the envelope. A normal JSON Value keeps
//! only the last occurrence of a name, hiding conflicting identities or changes.

use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

pub(super) struct UpdateJson(pub Value);

impl<'de> Deserialize<'de> for UpdateJson {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(UpdateVisitor)
    }
}

struct UpdateVisitor;

impl<'de> Visitor<'de> for UpdateVisitor {
    type Value = UpdateJson;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON update response")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<UpdateJson, A::Error> {
        let mut object = Map::new();
        while let Some((key, UpdateJson(value))) = map.next_entry::<String, UpdateJson>()? {
            if let Some(previous) = object.get_mut(&key) {
                // Invalidate only the ambiguous member. A duplicate change
                // cannot erase an independent, matching identity. A repeated
                // error flag must never hide an explicit refusal.
                *previous = if key == "error"
                    && (previous.as_bool() == Some(true) || value.as_bool() == Some(true))
                {
                    Value::Bool(true)
                } else {
                    Value::Null
                };
            } else {
                object.insert(key, value);
            }
        }
        Ok(UpdateJson(Value::Object(object)))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<UpdateJson, A::Error> {
        let mut items = Vec::new();
        while let Some(UpdateJson(item)) = seq.next_element()? {
            items.push(item);
        }
        Ok(UpdateJson(Value::Array(items)))
    }

    fn visit_unit<E>(self) -> Result<UpdateJson, E> {
        Ok(UpdateJson(Value::Null))
    }

    fn visit_bool<E>(self, value: bool) -> Result<UpdateJson, E> {
        Ok(UpdateJson(value.into()))
    }

    fn visit_str<E>(self, value: &str) -> Result<UpdateJson, E> {
        Ok(UpdateJson(value.into()))
    }

    fn visit_i64<E>(self, value: i64) -> Result<UpdateJson, E> {
        Ok(UpdateJson(value.into()))
    }

    fn visit_u64<E>(self, value: u64) -> Result<UpdateJson, E> {
        Ok(UpdateJson(value.into()))
    }

    fn visit_f64<E>(self, value: f64) -> Result<UpdateJson, E> {
        Ok(UpdateJson(value.into()))
    }
}
