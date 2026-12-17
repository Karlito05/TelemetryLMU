use std::{fmt, sync::RwLock};

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use eframe::egui::TextureHandle;
use serde::de::{self, SeqAccess, Visitor};

#[derive(serde::Deserialize, serde::Serialize, Default)]
#[serde(default)]
pub struct SettingsProvider {
    pub name: RwLock<String>,
    pub in_game_name: RwLock<String>,
    pub record_laps: RwLock<bool>,
    pub record_save_path: RwLock<String>,
    pub pfp_bytes: RwLock<Option<PngBytes>>,
    #[serde(skip)] // textures can't be serialized, recreate on load
    pub pfp_texture: RwLock<Option<TextureHandle>>,
    pub log_all_cars: RwLock<bool>,
}

impl fmt::Debug for SettingsProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsProvider")
            .field("name", &self.name)
            .field("in_game_name", &self.in_game_name)
            .field("record_laps", &self.record_laps)
            .field("record_save_path", &self.record_save_path)
            .field("pfp_bytes", &self.pfp_bytes)
            .field("log_all_cars", &self.log_all_cars)
            .finish()
    }
}

/// An encoded image, stored in the save file as a base64 string.
///
/// A plain `Vec<u8>` is written as a list of numbers (`[137, 80, 78, ...]`), about 4× the
/// image size; base64 is about 1.33×. Saves in the old list format still load.
#[derive(Clone, PartialEq, Eq)]
pub struct PngBytes(pub Vec<u8>);

impl fmt::Debug for PngBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PngBytes({} bytes)", self.0.len())
    }
}

impl serde::Serialize for PngBytes {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&BASE64.encode(&self.0))
    }
}

impl<'de> serde::Deserialize<'de> for PngBytes {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PngBytesVisitor;

        impl<'de> Visitor<'de> for PngBytesVisitor {
            type Value = PngBytes;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a base64 string or a list of bytes")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<PngBytes, E> {
                BASE64.decode(v).map(PngBytes).map_err(E::custom)
            }

            fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<PngBytes, E> {
                Ok(PngBytes(v.to_vec()))
            }

            /// The format used before base64.
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<PngBytes, A::Error> {
                let mut bytes = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(byte) = seq.next_element::<u8>()? {
                    bytes.push(byte);
                }
                Ok(PngBytes(bytes))
            }
        }

        deserializer.deserialize_any(PngBytesVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::PngBytes;

    #[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
    struct Holder {
        pfp: Option<PngBytes>,
    }

    #[test]
    fn png_bytes_round_trips_as_base64() {
        let holder = Holder {
            pfp: Some(PngBytes(vec![137, 80, 78, 71, 0, 255])),
        };
        let ron = ron::to_string(&holder).unwrap();
        assert_eq!(ron, r#"(pfp:Some("iVBORwD/"))"#);
        assert_eq!(ron::from_str::<Holder>(&ron).unwrap(), holder);
    }

    #[test]
    fn png_bytes_reads_legacy_byte_list() {
        let legacy = "(pfp:Some([137,80,78,71,0,255]))";
        assert_eq!(
            ron::from_str::<Holder>(legacy).unwrap().pfp,
            Some(PngBytes(vec![137, 80, 78, 71, 0, 255]))
        );
        assert_eq!(ron::from_str::<Holder>("(pfp:None)").unwrap().pfp, None);
    }
}
