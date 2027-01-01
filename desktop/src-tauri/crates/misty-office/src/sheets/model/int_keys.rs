use core::fmt;
use core::marker::PhantomData;
use core::str::FromStr;
use std::collections::BTreeMap;

use serde::de::{Deserialize, Deserializer, Error, MapAccess, Visitor};

struct IntKey<K>(K);

impl<'de, K> Deserialize<'de> for IntKey<K>
where
    K: FromStr + TryFrom<u64> + TryFrom<i64>,
    <K as FromStr>::Err: fmt::Display,
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct KeyVisitor<K>(PhantomData<K>);

        impl<K> Visitor<'_> for KeyVisitor<K>
        where
            K: FromStr + TryFrom<u64> + TryFrom<i64>,
            <K as FromStr>::Err: fmt::Display,
        {
            type Value = IntKey<K>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an integer, or an integer written as a string")
            }

            fn visit_str<E: Error>(self, value: &str) -> Result<Self::Value, E> {
                value.parse::<K>().map(IntKey).map_err(Error::custom)
            }

            fn visit_u64<E: Error>(self, value: u64) -> Result<Self::Value, E> {
                K::try_from(value)
                    .map(IntKey)
                    .map_err(|_| E::custom(format!("map key {value} is out of range")))
            }

            fn visit_i64<E: Error>(self, value: i64) -> Result<Self::Value, E> {
                K::try_from(value)
                    .map(IntKey)
                    .map_err(|_| E::custom(format!("map key {value} is out of range")))
            }
        }

        deserializer.deserialize_any(KeyVisitor(PhantomData))
    }
}

pub fn deserialize<'de, D, K, V>(deserializer: D) -> Result<BTreeMap<K, V>, D::Error>
where
    D: Deserializer<'de>,
    K: Ord + FromStr + TryFrom<u64> + TryFrom<i64>,
    <K as FromStr>::Err: fmt::Display,
    V: Deserialize<'de>,
{
    struct MapVisitor<K, V>(PhantomData<(K, V)>);

    impl<'de, K, V> Visitor<'de> for MapVisitor<K, V>
    where
        K: Ord + FromStr + TryFrom<u64> + TryFrom<i64>,
        <K as FromStr>::Err: fmt::Display,
        V: Deserialize<'de>,
    {
        type Value = BTreeMap<K, V>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a map keyed by integers")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
            let mut out = BTreeMap::new();
            while let Some(IntKey(key)) = access.next_key::<IntKey<K>>()? {
                out.insert(key, access.next_value()?);
            }
            Ok(out)
        }
    }

    deserializer.deserialize_map(MapVisitor(PhantomData))
}
