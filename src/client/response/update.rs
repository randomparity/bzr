//! Detect ambiguity while decoding the envelope. A normal JSON Value keeps
//! only the last occurrence of a name, hiding conflicting identities or changes.

use serde::de::{DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

pub(super) struct UpdateJson(pub Value);

impl<'de> Deserialize<'de> for UpdateJson {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(UpdateVisitor::Envelope)
    }
}

#[cfg(test)]
pub(super) fn collision_json(body: &[u8]) -> serde_json::Result<Value> {
    let mut decoder = serde_json::Deserializer::from_slice(body);
    let value = UpdateVisitor::Collision.deserialize(&mut decoder)?;
    decoder.end()?;
    Ok(value.0)
}

#[derive(Clone, Copy)]
enum UpdateVisitor {
    Envelope,
    Evidence,
    #[cfg(test)]
    Collision,
}

impl UpdateVisitor {
    fn child(self) -> Self {
        match self {
            #[cfg(test)]
            Self::Collision => Self::Collision,
            Self::Envelope | Self::Evidence => Self::Evidence,
        }
    }
}

impl<'de> DeserializeSeed<'de> for UpdateVisitor {
    type Value = UpdateJson;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<UpdateJson, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for UpdateVisitor {
    type Value = UpdateJson;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON update response")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<UpdateJson, A::Error> {
        let mut object = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            #[cfg(test)]
            if matches!(self, Self::Collision) && object.contains_key(&key) {
                return Err(serde::de::Error::custom(
                    "duplicate collision response member",
                ));
            }
            let value = if matches!(self, Self::Envelope) && key != "bugs" {
                // Preserve ordinary Value decoding for all server metadata.
                // A repeated flag must never hide an explicit refusal.
                let value = map.next_value::<Value>()?;
                if key == "error" && object.get(&key) == Some(&Value::Bool(true)) {
                    continue;
                }
                value
            } else {
                // Invalidate only the duplicate member. An ambiguous change
                // must not erase an independent, matching bug identity.
                let UpdateJson(item) = map.next_value_seed(self.child())?;
                if object.contains_key(&key) {
                    Value::Null
                } else {
                    item
                }
            };
            object.insert(key, value);
        }
        Ok(UpdateJson(Value::Object(object)))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<UpdateJson, A::Error> {
        let mut items = Vec::new();
        while let Some(UpdateJson(item)) = seq.next_element_seed(self.child())? {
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
