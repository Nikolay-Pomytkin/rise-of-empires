//! How a set of changes is written: only what changed, and nothing for what
//! didn't.

use std::fmt;
use std::marker::PhantomData;

use serde::de::{Error, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use shared::EntityId;

/// A struct of changes. Each field given as `name: Type` becomes an
/// `Option<Type>`, `Some` where there is something new. It is written as a
/// bit mask that says which are there, the first field in its lowest bit,
/// and then those. Up to 32 fields; a mask with only the first seven takes
/// one byte.
macro_rules! sparse {
    (
        $(#[$doc:meta])*
        pub struct $name:ident {
            $($(#[$field_doc:meta])* $field:ident: $type:ty,)*
        }
    ) => {
        $(#[$doc])*
        #[derive(Debug, Clone)]
        pub struct $name {
            $($(#[$field_doc])* $field: Option<$type>,)*
        }

        impl $name {
            /// Nothing changed.
            pub fn is_empty(&self) -> bool {
                $(self.$field.is_none())&&*
            }
        }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                use serde::ser::SerializeTuple;
                let there = [$(self.$field.is_some()),*];
                let mask = there.iter().rev().fold(0u32, |mask, &there| (mask << 1) | u32::from(there));
                let mut tuple = serializer.serialize_tuple(1 + there.len())?;
                tuple.serialize_element(&mask)?;
                $(if let Some(value) = &self.$field {
                    tuple.serialize_element(value)?;
                })*
                tuple.end()
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                struct Fields;
                impl<'de> serde::de::Visitor<'de> for Fields {
                    type Value = $name;

                    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                        f.write_str(concat!("the fields of ", stringify!($name)))
                    }

                    fn visit_seq<A: serde::de::SeqAccess<'de>>(
                        self,
                        mut from: A,
                    ) -> Result<$name, A::Error> {
                        let mut mask: u32 = crate::delta::sparse::next(&mut from)?;
                        $(let $field = {
                            let there = mask & 1 == 1;
                            mask >>= 1;
                            if there { Some(crate::delta::sparse::next(&mut from)?) } else { None }
                        };)*
                        if mask != 0 {
                            return Err(serde::de::Error::custom("a change to an unknown field"));
                        }
                        Ok($name { $($field),* })
                    }
                }

                const FIELDS: usize = [$(stringify!($field)),*].len();
                const { assert!(FIELDS <= 32, "the mask has 32 bits") };
                deserializer.deserialize_tuple(1 + FIELDS, Fields)
            }
        }
    };
}
pub(super) use sparse;

/// The next thing written, which has to be there.
pub(super) fn next<'de, T: Deserialize<'de>, A: SeqAccess<'de>>(
    from: &mut A,
) -> Result<T, A::Error> {
    from.next_element()?
        .ok_or_else(|| Error::custom("a change ends early"))
}

/// Things that belong to entities, in id order. Each id is written as the
/// step from the one before, which takes one byte where most neighbours
/// changed too.
#[derive(Debug, Clone)]
pub struct ById<T>(pub Vec<(EntityId, T)>);

impl<T> ById<T> {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn ids(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.0.iter().map(|&(id, _)| id)
    }
}

impl<T: Serialize> Serialize for ById<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut last = 0;
        serializer.collect_seq(self.0.iter().map(|(id, thing)| {
            let step = id.0.wrapping_sub(last);
            last = id.0;
            (step, thing)
        }))
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for ById<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Things<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Things<T> {
            type Value = ById<T>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("things by the ids of their entities")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut from: A) -> Result<ById<T>, A::Error> {
                // What a frame claims is no reason to reserve that much.
                let mut things = Vec::with_capacity(from.size_hint().unwrap_or(0).min(1024));
                let mut last = 0u64;
                while let Some((step, thing)) = from.next_element::<(u64, T)>()? {
                    last = last.wrapping_add(step);
                    things.push((EntityId(last), thing));
                }
                Ok(ById(things))
            }
        }
        deserializer.deserialize_seq(Things(PhantomData))
    }
}
