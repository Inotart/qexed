//! Pure value layer for entity attributes (no world/entity runtime types).

use std::collections::BTreeMap;

use crate::generated::attributes::AttributeKind;

/// Vanilla attribute modifier operation (`AttributeModifier.Operation`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AttributeOperation {
    /// Added to the base value before multipliers (`ADD_VALUE`).
    AddValue,
    /// Added to a multiplier applied to the base value (`ADD_MULTIPLIED_BASE`).
    AddMultipliedBase,
    /// Multiplies the final value (`ADD_MULTIPLIED_TOTAL`).
    AddMultipliedTotal,
}

/// A named attribute modifier.
#[derive(Clone, PartialEq, Debug)]
pub struct AttributeModifier {
    pub id: String,
    pub amount: f64,
    pub operation: AttributeOperation,
}

impl AttributeModifier {
    pub fn new(id: impl Into<String>, amount: f64, operation: AttributeOperation) -> Self {
        Self { id: id.into(), amount, operation }
    }
}

/// Runtime instance of one attribute: base value + modifiers, clamped to metadata range.
#[derive(Clone, PartialEq, Debug)]
pub struct AttributeInstance {
    kind: AttributeKind,
    base: f64,
    modifiers: Vec<AttributeModifier>,
}

impl AttributeInstance {
    /// Creates an instance initialized to the attribute's 26.4.1 default value.
    pub fn new(kind: AttributeKind) -> Self {
        Self { kind, base: kind.default_value(), modifiers: Vec::new() }
    }

    /// Creates an instance with an explicit base value (sanitized to `[min, max]`).
    pub fn with_base(kind: AttributeKind, base: f64) -> Self {
        let mut inst = Self::new(kind);
        inst.set_base_value(base);
        inst
    }

    pub const fn kind(&self) -> AttributeKind {
        self.kind
    }

    pub const fn base_value(&self) -> f64 {
        self.base
    }

    pub fn set_base_value(&mut self, value: f64) {
        self.base = self.sanitize(value);
    }

    /// Runs `RangedAttribute.sanitizeValue`: clamp into `[min, max]`.
    pub fn sanitize(&self, value: f64) -> f64 {
        let meta = self.kind.meta();
        if value.is_nan() {
            return meta.default;
        }
        value.clamp(meta.min, meta.max)
    }

    pub fn modifiers(&self) -> &[AttributeModifier] {
        &self.modifiers
    }

    /// Adds (or replaces) a modifier with the same id, mirroring vanilla attribute maps.
    pub fn add_modifier(&mut self, modifier: AttributeModifier) {
        if let Some(existing) = self.modifiers.iter_mut().find(|m| m.id == modifier.id) {
            *existing = modifier;
        } else {
            self.modifiers.push(modifier);
        }
    }

    pub fn remove_modifier(&mut self, id: &str) -> bool {
        let before = self.modifiers.len();
        self.modifiers.retain(|m| m.id != id);
        self.modifiers.len() != before
    }

    pub fn clear_modifiers(&mut self) {
        self.modifiers.clear();
    }

    /// Computes the final value with vanilla operation ordering and range clamping.
    pub fn value(&self) -> f64 {
        let mut additive = self.base;
        let mut base_factor = 0.0_f64;
        let mut total_factor = 1.0_f64;
        for modifier in &self.modifiers {
            match modifier.operation {
                AttributeOperation::AddValue => additive += modifier.amount,
                AttributeOperation::AddMultipliedBase => base_factor += modifier.amount,
                AttributeOperation::AddMultipliedTotal => total_factor *= 1.0 + modifier.amount,
            }
        }
        let raw = (additive + self.base * base_factor) * total_factor;
        self.sanitize(raw)
    }
}

/// Small deterministic map of [`AttributeKind`] -> [`AttributeInstance`].
#[derive(Clone, Default, PartialEq, Debug)]
pub struct AttributeMap {
    instances: BTreeMap<AttributeKind, AttributeInstance>,
}

impl AttributeMap {
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds a map from generated exact `DefaultAttributes` entries.
    pub fn from_entries(entries: &[(AttributeKind, f64)]) -> Self {
        let mut map = Self::new();
        for &(kind, base) in entries {
            map.insert(AttributeInstance::with_base(kind, base));
        }
        map
    }

    pub fn insert(&mut self, instance: AttributeInstance) -> Option<AttributeInstance> {
        self.instances.insert(instance.kind(), instance)
    }

    pub fn get(&self, kind: AttributeKind) -> Option<&AttributeInstance> {
        self.instances.get(&kind)
    }

    pub fn get_mut(&mut self, kind: AttributeKind) -> Option<&mut AttributeInstance> {
        self.instances.get_mut(&kind)
    }

    pub fn contains(&self, kind: AttributeKind) -> bool {
        self.instances.contains_key(&kind)
    }

    pub fn value(&self, kind: AttributeKind) -> Option<f64> {
        self.instances.get(&kind).map(AttributeInstance::value)
    }

    pub fn base_value(&self, kind: AttributeKind) -> Option<f64> {
        self.instances.get(&kind).map(AttributeInstance::base_value)
    }

    pub fn set_base_value(&mut self, kind: AttributeKind, value: f64) -> bool {
        match self.instances.get_mut(&kind) {
            Some(instance) => {
                instance.set_base_value(value);
                true
            }
            None => false,
        }
    }

    pub fn len(&self) -> usize {
        self.instances.len()
    }

    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (AttributeKind, &AttributeInstance)> {
        self.instances.iter().map(|(&k, v)| (k, v))
    }
}

impl IntoIterator for AttributeMap {
    type Item = (AttributeKind, AttributeInstance);
    type IntoIter = std::collections::btree_map::IntoIter<AttributeKind, AttributeInstance>;

    fn into_iter(self) -> Self::IntoIter {
        self.instances.into_iter()
    }
}
