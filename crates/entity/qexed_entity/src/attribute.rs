//! Pure value layer for entity attributes (no world/entity runtime types).
//!
//! Ordering and clamping mirror 26.4.1 `AttributeInstance#calculateValue` and
//! `RangedAttribute#sanitizeValue`:
//!
//! ```text
//! v = baseValue
//! for ADD_VALUE:            v += amount
//! for ADD_MULTIPLIED_BASE:  v += (baseValue + sum(ADD_VALUE)) * amount
//! for ADD_MULTIPLIED_TOTAL: v *= (1.0 + amount)
//! return clamp_or_min_on_nan(v, min, max)
//! ```

use std::collections::BTreeMap;

use crate::generated::attributes::AttributeKind;

/// Vanilla attribute modifier operation (`AttributeModifier.Operation`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AttributeOperation {
    /// Added to the base value before multipliers (`add_value`, id 0).
    AddValue,
    /// Added to a multiplier applied to the post-`ADD_VALUE` sum (`add_multiplied_base`, id 1).
    AddMultipliedBase,
    /// Multiplies the final value (`add_multiplied_total`, id 2).
    AddMultipliedTotal,
}

impl AttributeOperation {
    /// Enum declaration order in `AttributeModifier$Operation.<clinit>`.
    pub const ALL: [AttributeOperation; 3] = [
        AttributeOperation::AddValue,
        AttributeOperation::AddMultipliedBase,
        AttributeOperation::AddMultipliedTotal,
    ];

    pub const fn id(self) -> u8 {
        self as u8
    }

    pub const fn name(self) -> &'static str {
        match self {
            AttributeOperation::AddValue => "add_value",
            AttributeOperation::AddMultipliedBase => "add_multiplied_base",
            AttributeOperation::AddMultipliedTotal => "add_multiplied_total",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "add_value" | "ADD_VALUE" => Some(AttributeOperation::AddValue),
            "add_multiplied_base" | "ADD_MULTIPLIED_BASE" => Some(AttributeOperation::AddMultipliedBase),
            "add_multiplied_total" | "ADD_MULTIPLIED_TOTAL" => Some(AttributeOperation::AddMultipliedTotal),
            _ => None,
        }
    }
}

/// Vanilla modifier lifetime: permanent modifiers survive item/enchantment reloads,
/// transient modifiers are re-applied from equipment/effects (`AttributeInstance`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AttributeModifierScope {
    Permanent,
    Transient,
}

/// A named attribute modifier (`AttributeModifier` record: id, amount, operation).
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

    pub fn is(&self, id: &str) -> bool {
        self.id == id
    }
}

/// Runtime instance of one attribute: base value + modifiers, clamped on evaluation.
#[derive(Clone, PartialEq, Debug)]
pub struct AttributeInstance {
    kind: AttributeKind,
    base: f64,
    modifiers: Vec<(AttributeModifier, AttributeModifierScope)>,
}

impl AttributeInstance {
    /// Creates an instance initialized to the attribute's 26.4.1 default value.
    pub fn new(kind: AttributeKind) -> Self {
        Self { kind, base: kind.default_value(), modifiers: Vec::new() }
    }

    /// Creates an instance with an explicit base value (stored verbatim, like vanilla).
    pub fn with_base(kind: AttributeKind, base: f64) -> Self {
        let mut inst = Self::new(kind);
        inst.set_base_value(base);
        inst
    }

    pub const fn kind(&self) -> AttributeKind {
        self.kind
    }

    /// Raw `AttributeInstance.baseValue` (vanilla does not clamp on `setBaseValue`).
    pub const fn base_value(&self) -> f64 {
        self.base
    }

    /// Mirrors `AttributeInstance#setBaseValue`: stores the value and marks dirty.
    pub fn set_base_value(&mut self, value: f64) {
        self.base = value;
    }

    /// Runs `RangedAttribute#sanitizeValue`: NaN yields `min`, otherwise clamp to `[min, max]`.
    pub fn sanitize(&self, value: f64) -> f64 {
        let meta = self.kind.meta();
        if value.is_nan() {
            return meta.min;
        }
        value.clamp(meta.min, meta.max)
    }

    pub fn modifiers(&self) -> Vec<AttributeModifier> {
        self.modifiers.iter().map(|(m, _)| m.clone()).collect()
    }

    pub fn permanent_modifiers(&self) -> Vec<AttributeModifier> {
        self.modifiers
            .iter()
            .filter(|(_, scope)| *scope == AttributeModifierScope::Permanent)
            .map(|(m, _)| m.clone())
            .collect()
    }

    pub fn transient_modifiers(&self) -> Vec<AttributeModifier> {
        self.modifiers
            .iter()
            .filter(|(_, scope)| *scope == AttributeModifierScope::Transient)
            .map(|(m, _)| m.clone())
            .collect()
    }

    /// Modifiers of one operation in insertion order (mirrors vanilla `EnumMap` grouping).
    pub fn modifiers_by_operation(&self, operation: AttributeOperation) -> Vec<AttributeModifier> {
        self.modifiers
            .iter()
            .filter(|(m, _)| m.operation == operation)
            .map(|(m, _)| m.clone())
            .collect()
    }

    pub fn get_modifier(&self, id: &str) -> Option<&AttributeModifier> {
        self.modifiers.iter().find(|(m, _)| m.id == id).map(|(m, _)| m)
    }

    pub fn has_modifier(&self, id: &str) -> bool {
        self.get_modifier(id).is_some()
    }

    /// Adds (or replaces) a transient modifier with the same id.
    pub fn add_modifier(&mut self, modifier: AttributeModifier) {
        self.add_modifier_scoped(modifier, AttributeModifierScope::Transient);
    }

    /// Adds (or replaces) a modifier with an explicit lifetime.
    pub fn add_modifier_scoped(&mut self, modifier: AttributeModifier, scope: AttributeModifierScope) {
        if let Some(existing) = self.modifiers.iter_mut().find(|(m, _)| m.id == modifier.id) {
            *existing = (modifier, scope);
        } else {
            self.modifiers.push((modifier, scope));
        }
    }

    /// `addOrReplacePermanentModifier`: permanent modifiers override transient ones with the same id.
    pub fn add_or_replace_permanent_modifier(&mut self, modifier: AttributeModifier) {
        self.add_modifier_scoped(modifier, AttributeModifierScope::Permanent);
    }

    /// `addOrUpdateTransientModifier`: does not overwrite an existing permanent modifier.
    pub fn add_or_update_transient_modifier(&mut self, modifier: AttributeModifier) {
        if let Some((_, scope)) = self.modifiers.iter().find(|(m, _)| m.id == modifier.id)
            && *scope == AttributeModifierScope::Permanent
        {
            return;
        }
        self.add_modifier_scoped(modifier, AttributeModifierScope::Transient);
    }

    pub fn remove_modifier(&mut self, id: &str) -> bool {
        let before = self.modifiers.len();
        self.modifiers.retain(|(m, _)| m.id != id);
        self.modifiers.len() != before
    }

    pub fn clear_modifiers(&mut self) {
        self.modifiers.clear();
    }

    /// `AttributeInstance#calculateValue` before the final `sanitizeValue` call.
    pub fn raw_value(&self) -> f64 {
        let mut additive = self.base;
        for modifier in self.modifiers_by_operation(AttributeOperation::AddValue) {
            additive += modifier.amount;
        }
        let mut value = additive;
        for modifier in self.modifiers_by_operation(AttributeOperation::AddMultipliedBase) {
            value += additive * modifier.amount;
        }
        for modifier in self.modifiers_by_operation(AttributeOperation::AddMultipliedTotal) {
            value *= 1.0 + modifier.amount;
        }
        value
    }

    /// Computes the final value with vanilla operation ordering and range clamping.
    pub fn value(&self) -> f64 {
        self.sanitize(self.raw_value())
    }

    /// `AttributeInstance#replaceFrom`: copy base value and all modifiers from another instance.
    pub fn replace_from(&mut self, other: &AttributeInstance) {
        self.base = other.base;
        self.modifiers = other.modifiers.clone();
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
