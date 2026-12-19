//! A patch: the modules in the rack, the cables between their jacks, the
//! modulation routed onto knobs, controller mappings and macros. Saved as JSON.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::modules;

pub const FORMAT: &str = "ouroboros-synth-1";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ModuleInst {
    pub id: u32,
    pub kind: String,
    /// Rack position: column (in units) and row.
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    /// Overrides the module's poly/mono default, when it can switch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poly: Option<bool>,
    #[serde(default)]
    pub knobs: BTreeMap<String, f32>,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub data: serde_json::Value,
    /// A name the user gave it ("Lead VCO").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

/// (module id, port or knob id)
pub type End = (u32, String);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Cable {
    pub from: End,
    pub to: End,
    #[serde(default = "one")]
    pub amount: f32,
}

fn one() -> f32 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Knob { module: u32, knob: String },
    Macro { index: usize },
    Volume,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Mapping {
    /// 1–16; 0 = any channel.
    pub channel: u8,
    pub cc: u8,
    pub target: Target,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Patch {
    pub format: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub notes: String,
    /// Voices for poly modules, 1–16.
    pub voices: usize,
    /// Mono mode: one voice, last-note priority.
    #[serde(default)]
    pub mono: bool,
    /// In mono mode, keep the envelope going when notes overlap.
    #[serde(default)]
    pub legato: bool,
    pub modules: Vec<ModuleInst>,
    /// Jack to jack.
    #[serde(default)]
    pub cables: Vec<Cable>,
    /// Output jack onto a knob (`to.1` is the knob id).
    #[serde(default)]
    pub mods: Vec<Cable>,
    #[serde(default)]
    pub mappings: Vec<Mapping>,
    #[serde(default)]
    pub macro_names: Vec<String>,
}

impl Default for Patch {
    fn default() -> Self {
        Patch {
            format: FORMAT.into(),
            name: "Init".into(),
            category: String::new(),
            notes: String::new(),
            voices: 8,
            mono: false,
            legato: false,
            modules: vec![],
            cables: vec![],
            mods: vec![],
            mappings: vec![],
            macro_names: vec![],
        }
    }
}

impl Patch {
    pub fn from_json(s: &str) -> Result<Patch, String> {
        let p: Patch = serde_json::from_str(s).map_err(|e| e.to_string())?;
        if p.format != FORMAT {
            return Err(format!("not an Ouroboros Synth patch ({})", p.format));
        }
        Ok(p)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn module(&self, id: u32) -> Option<&ModuleInst> {
        self.modules.iter().find(|m| m.id == id)
    }

    pub fn module_mut(&mut self, id: u32) -> Option<&mut ModuleInst> {
        self.modules.iter_mut().find(|m| m.id == id)
    }

    pub fn next_id(&self) -> u32 {
        self.modules.iter().map(|m| m.id).max().unwrap_or(0) + 1
    }

    /// Adds a module with its default knob values and returns its id.
    pub fn add(&mut self, kind: &str, x: i32, y: i32) -> Option<u32> {
        let d = modules::find(kind)?;
        let id = self.next_id();
        let knobs = d.knobs.iter().map(|k| (k.id.to_string(), k.default)).collect();
        self.modules.push(ModuleInst {
            id,
            kind: kind.into(),
            x,
            y,
            poly: None,
            knobs,
            data: serde_json::Value::Null,
            label: String::new(),
        });
        Some(id)
    }

    pub fn remove(&mut self, id: u32) {
        self.modules.retain(|m| m.id != id);
        self.cables.retain(|c| c.from.0 != id && c.to.0 != id);
        self.mods.retain(|c| c.from.0 != id && c.to.0 != id);
        self.mappings.retain(|m| !matches!(m.target, Target::Knob { module, .. } if module == id));
    }

    /// Connects two jacks, or changes the amount of an existing cable.
    pub fn connect(&mut self, from: (u32, &str), to: (u32, &str), amount: f32) {
        let from = (from.0, from.1.to_string());
        let to = (to.0, to.1.to_string());
        if let Some(c) = self.cables.iter_mut().find(|c| c.from == from && c.to == to) {
            c.amount = amount;
        } else {
            self.cables.push(Cable { from, to, amount });
        }
    }

    pub fn disconnect(&mut self, from: &End, to: &End) {
        self.cables.retain(|c| !(&c.from == from && &c.to == to));
    }

    /// Routes an output onto a knob, or changes the depth (−1..1 of the knob's range).
    pub fn modulate(&mut self, from: (u32, &str), to: (u32, &str), amount: f32) {
        let from = (from.0, from.1.to_string());
        let to = (to.0, to.1.to_string());
        if let Some(c) = self.mods.iter_mut().find(|c| c.from == from && c.to == to) {
            c.amount = amount;
        } else {
            self.mods.push(Cable { from, to, amount });
        }
    }

    pub fn knob(&self, id: u32, knob: &str) -> Option<f32> {
        let m = self.module(id)?;
        if let Some(v) = m.knobs.get(knob) {
            return Some(*v);
        }
        let d = modules::find(&m.kind)?;
        d.knobs.iter().find(|k| k.id == knob).map(|k| k.default)
    }

    pub fn is_poly(&self, m: &ModuleInst) -> bool {
        match modules::find(&m.kind) {
            Some(d) if d.poly_switchable => m.poly.unwrap_or(d.poly),
            Some(d) => d.poly,
            None => false,
        }
    }

    /// Problems that stop the patch from loading: unknown modules, ports or knobs.
    pub fn check(&self) -> Vec<String> {
        let mut errs = vec![];
        let mut ids = std::collections::HashSet::new();
        for m in &self.modules {
            if !ids.insert(m.id) {
                errs.push(format!("two modules have id {}", m.id));
            }
            if modules::find(&m.kind).is_none() {
                errs.push(format!("unknown module '{}'", m.kind));
            }
        }
        let desc = |id: u32| self.module(id).and_then(|m| modules::find(&m.kind));
        for c in &self.cables {
            match (desc(c.from.0), desc(c.to.0)) {
                (Some(a), Some(b)) => {
                    if a.output(&c.from.1).is_none() {
                        errs.push(format!("{} has no output '{}'", a.name, c.from.1));
                    }
                    if b.input(&c.to.1).is_none() {
                        errs.push(format!("{} has no input '{}'", b.name, c.to.1));
                    }
                }
                _ => errs.push(format!("a cable goes to a missing module ({:?} → {:?})", c.from, c.to)),
            }
        }
        for c in &self.mods {
            match (desc(c.from.0), desc(c.to.0)) {
                (Some(a), Some(b)) => {
                    if a.output(&c.from.1).is_none() {
                        errs.push(format!("{} has no output '{}'", a.name, c.from.1));
                    }
                    if b.knob(&c.to.1).is_none() {
                        errs.push(format!("{} has no knob '{}'", b.name, c.to.1));
                    }
                }
                _ => errs.push("a modulation goes to a missing module".into()),
            }
        }
        errs
    }
}
