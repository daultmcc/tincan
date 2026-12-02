//! Presets and their TOML file format (DESIGN.md, Presets).

use crate::filter::Filter;
use crate::tilt::clamp_tilt;
use crate::store::{Store, StoreError, Stored, check_format};
use serde::{Deserialize, Serialize};

pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preset {
    pub name: String,
    /// Spectral tilt in dB/octave, pivoting at 1 kHz; 0 for none.
    pub tilt: f64,
    pub filters: Vec<Filter>,
}

#[derive(Serialize, Deserialize)]
struct PresetFile {
    format: u32,
    name: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    tilt: f64,
    #[serde(default, rename = "filter")]
    filters: Vec<Filter>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

pub type PresetStore = Store<Preset>;

impl Stored for Preset {
    const KIND: &'static str = "preset";

    fn parse(text: &str) -> Result<Preset, StoreError> {
        check_format(Self::KIND, text, FORMAT_VERSION)?;
        let file: PresetFile = toml::from_str(text).map_err(|e| StoreError::invalid(Self::KIND, e))?;
        Ok(Preset {
            name: file.name,
            tilt: clamp_tilt(file.tilt),
            filters: file.filters.into_iter().map(Filter::clamped).collect(),
        })
    }

    fn to_toml(&self) -> String {
        let file =
            PresetFile { format: FORMAT_VERSION, name: self.name.clone(), tilt: self.tilt, filters: self.filters.clone() };
        toml::to_string(&file).expect("presets always serialize")
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn set_name(&mut self, name: String) {
        self.name = name;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::{Channel, FilterType};

    fn sample() -> Preset {
        Preset {
            name: "Sundara resonances".into(),
            tilt: -0.5,
            filters: vec![
                Filter { kind: FilterType::Bell, channel: Channel::L, frequency: 6150.0, gain: -4.2, q: 6.5, enabled: true },
                Filter { kind: FilterType::HighShelf, channel: Channel::LR, frequency: 9000.0, gain: 2.0, q: 0.7, enabled: false },
            ],
        }
    }

    #[test]
    fn round_trip_and_documented_format() {
        let p = sample();
        assert_eq!(Preset::parse(&p.to_toml()).unwrap(), p);
        let doc = r#"
format = 1
name = "Sundara resonances"

[[filter]]
type = "bell"
channel = "LR"
frequency = 6150.0
gain = -4.2
q = 6.5
enabled = true
future_key = 3
"#;
        let parsed = Preset::parse(doc).unwrap();
        assert_eq!(parsed.filters[0].kind, FilterType::Bell);
        assert_eq!(parsed.tilt, 0.0);
        assert!(!Preset { tilt: 0.0, ..p.clone() }.to_toml().contains("tilt"));
        let tilted = Preset::parse("format = 1\nname = \"x\"\ntilt = -9.0").unwrap();
        assert_eq!(tilted.tilt, crate::tilt::MIN_TILT);
        assert!(matches!(Preset::parse("format = 2\nname = \"x\""), Err(StoreError::NewerFormat { found: 2, .. })));
    }

    #[test]
    fn store_operations() {
        let dir = tempfile::tempdir().unwrap();
        let store = PresetStore::new(dir.path().join("presets"));
        let id = store.create(&sample()).unwrap();
        assert_eq!(id, "sundara-resonances");
        assert!(matches!(store.create(&sample()), Err(StoreError::NameTaken { .. })));
        assert_eq!(store.unused_name("Sundara Resonances"), "Sundara Resonances 2");
        let id2 = store.rename(&id, "Tonality").unwrap();
        assert_eq!(id2, "tonality");
        assert!(!store.exists(&id));
        assert_eq!(store.load(&id2).unwrap().name, "Tonality");
        let out = dir.path().join("out.toml");
        store.export(&id2, &out).unwrap();
        assert!(matches!(store.import(&out, None, false), Err(StoreError::NameTaken { .. })));
        assert_eq!(store.import(&out, Some("Copy"), false).unwrap(), "copy");
        assert_eq!(store.import(&out, None, true).unwrap(), "tonality");
        let (list, errors) = store.list();
        assert_eq!(list.iter().map(|(i, _)| i.as_str()).collect::<Vec<_>>(), vec!["copy", "tonality"]);
        assert!(errors.is_empty());
        store.delete("copy").unwrap();
        assert_eq!(store.list().0.len(), 1);
    }
}
