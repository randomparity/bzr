//! Detect ambiguity while decoding the envelope. A normal JSON Value keeps
//! only the last occurrence of a name, hiding conflicting identities or changes.

use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

pub(super) struct UpdateJson {
    pub value: Value,
    pub duplicate: bool,
}

impl UpdateJson {
    fn new(value: Value) -> Self {
        Self {
            value,
            duplicate: false,
        }
    }
}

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
        let mut duplicate = false;
        while let Some((key, item)) = map.next_entry::<String, UpdateJson>()? {
            duplicate |= item.duplicate;
            // Do not let a repeated key hide an explicit server error.
            if key == "error" && object.get("error") == Some(&Value::Bool(true)) {
                duplicate = true;
                continue;
            }
            duplicate |= object.insert(key, item.value).is_some();
        }
        Ok(UpdateJson {
            value: Value::Object(object),
            duplicate,
        })
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<UpdateJson, A::Error> {
        let mut items = Vec::new();
        let mut duplicate = false;
        while let Some(item) = seq.next_element::<UpdateJson>()? {
            duplicate |= item.duplicate;
            items.push(item.value);
        }
        Ok(UpdateJson {
            value: Value::Array(items),
            duplicate,
        })
    }

    fn visit_unit<E>(self) -> Result<UpdateJson, E> {
        Ok(UpdateJson::new(Value::Null))
    }

    fn visit_bool<E>(self, value: bool) -> Result<UpdateJson, E> {
        Ok(UpdateJson::new(value.into()))
    }

    fn visit_str<E>(self, value: &str) -> Result<UpdateJson, E> {
        Ok(UpdateJson::new(value.into()))
    }

    fn visit_i64<E>(self, value: i64) -> Result<UpdateJson, E> {
        Ok(UpdateJson::new(value.into()))
    }

    fn visit_u64<E>(self, value: u64) -> Result<UpdateJson, E> {
        Ok(UpdateJson::new(value.into()))
    }

    fn visit_f64<E>(self, value: f64) -> Result<UpdateJson, E> {
        Ok(UpdateJson::new(value.into()))
    }
}
