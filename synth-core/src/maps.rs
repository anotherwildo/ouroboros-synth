//! Controller maps as files to share: which of a controller's CCs move the eight macros and
//! the volume. Those are in every patch; mappings onto one patch's own knobs stay in the patch.

use crate::patch::{Mapping, Patch, Target};
use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "ouroboros-synth-midi-map";
pub const VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Binding {
    /// 1–16; 0 = any channel.
    pub channel: u8,
    pub cc: u8,
    /// "Macro 1" to "Macro 8", or "Volume"
    pub target: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MapFile {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub made_by: String,
    pub bindings: Vec<Binding>,
}

fn target(name: &str) -> Option<Target> {
    if name == "Volume" {
        return Some(Target::Volume);
    }
    let n: usize = name.strip_prefix("Macro ")?.parse().ok()?;
    (1..=8).contains(&n).then(|| Target::Macro { index: n - 1 })
}

impl MapFile {
    /// The patch's macro and volume mappings, and how many others it has (on its own knobs).
    pub fn from_patch(p: &Patch, made_by: String) -> (Self, usize) {
        let mut bindings = vec![];
        let mut others = 0;
        for m in &p.mappings {
            let target = match &m.target {
                Target::Macro { index } => format!("Macro {}", index + 1),
                Target::Volume => "Volume".into(),
                Target::Knob { .. } => {
                    others += 1;
                    continue;
                }
            };
            bindings.push(Binding { channel: m.channel, cc: m.cc, target });
        }
        (Self { format: FORMAT.into(), version: VERSION, name: "Ouroboros Synth MIDI map".into(), made_by, bindings }, others)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let v: serde_json::Value = serde_json::from_str(text).map_err(|_| "it isn't a map file".to_string())?;
        match v.get("format").and_then(|f| f.as_str()) {
            Some(FORMAT) => {}
            Some("ouroboros-midi-map" | "beatpad-pad-map") => return Err("it's a map for another app".into()),
            _ => return Err("it isn't an Ouroboros Synth map".into()),
        }
        if v.get("version").and_then(|x| x.as_u64()).unwrap_or(1) > VERSION as u64 {
            return Err("it's from a newer version of the app".into());
        }
        let f: Self = serde_json::from_value(v).map_err(|e| e.to_string())?;
        if f.bindings.is_empty() {
            return Err("it has no controls in it".into());
        }
        if let Some(b) = f.bindings.iter().find(|b| b.channel > 16 || b.cc > 127 || target(&b.target).is_none()) {
            return Err(format!("it has a control that can't be used (CC {} to “{}”)", b.cc, b.target));
        }
        Ok(f)
    }

    /// Put it on the patch. The CCs it uses take their new jobs; other mappings stay.
    pub fn apply(&self, p: &mut Patch) {
        let same = |a: u8, b: u8| a == b || a == 0 || b == 0;
        p.mappings.retain(|m| !self.bindings.iter().any(|b| b.cc == m.cc && same(b.channel, m.channel)));
        p.mappings.extend(self.bindings.iter().filter_map(|b| Some(Mapping { channel: b.channel, cc: b.cc, target: target(&b.target)? })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::{self, Controller};

    #[test]
    fn there_and_back_on_another_patch() {
        let mut p = presets::init();
        presets::apply_controller(&mut p, Controller::Midimix);
        let (f, _) = MapFile::from_patch(&p, "test".into());
        assert_eq!(f.bindings.len(), 9, "eight macros and the volume");
        let f = MapFile::parse(&serde_json::to_string(&f).unwrap()).unwrap();
        let mut q = presets::init();
        q.mappings = vec![
            Mapping { channel: 0, cc: 19, target: Target::Volume },  // the MIDImix's first fader: replaced
            Mapping { channel: 2, cc: 19, target: Target::Volume },  // another channel: stays
            Mapping { channel: 1, cc: 99, target: Target::Volume },  // another CC: stays
        ];
        f.apply(&mut q);
        assert_eq!(q.mappings.len(), 11);
        assert!(q.mappings.contains(&Mapping { channel: 1, cc: 19, target: Target::Macro { index: 0 } }));
        assert!(!q.mappings.iter().any(|m| m.channel == 0));
    }

    #[test]
    fn wrong_files_say_why() {
        let bad = |t: &str| MapFile::parse(t).unwrap_err();
        assert!(bad("nope").contains("map file"));
        assert!(bad(r#"{"format":"ouroboros-midi-map","bindings":[]}"#).contains("another app"));
        assert!(bad(r#"{"format":"ouroboros-synth-midi-map","version":2}"#).contains("newer"));
        assert!(bad(r#"{"format":"ouroboros-synth-midi-map","bindings":[]}"#).contains("no controls"));
        assert!(bad(r#"{"format":"ouroboros-synth-midi-map","bindings":[{"channel":1,"cc":7,"target":"Macro 9"}]}"#).contains("Macro 9"));
    }
}
