//! Content loading: RON data -> plain structs consumed by the sim.
use serde::Deserialize;
use shapefront_sim::{Fx, Ruleset, UnitDef};

/// Unit ids simulated in Phase 1 (order defines the kind index).
pub const PHASE1_KINDS: [&str; 4] = ["circle", "square", "triangle", "dotring"];

#[derive(Debug, Deserialize)]
pub struct UnitRow {
    pub id: String,
    #[serde(default)]
    pub cost: u32,
    pub hp: i32,
    pub dmg: i32,
    pub speed: f32,
    pub range: f32,
    /// Projectile speed (units/s); absent = instant attack.
    #[serde(default)]
    pub projectile_speed: Option<f32>,
    // Other roster fields (role, cost, ...) are ignored by the sim.
}

#[derive(Debug, Deserialize)]
pub struct UnitsFile {
    pub units: Vec<UnitRow>,
    pub matrix: Vec<(String, String, f32)>,
}

#[derive(Debug)]
pub enum ContentError {
    Parse(String),
    MissingUnit(String),
}

impl std::fmt::Display for ContentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(e) => write!(f, "parse error: {e}"),
            Self::MissingUnit(u) => write!(f, "unit not found: {u}"),
        }
    }
}
impl std::error::Error for ContentError {}

/// Convert a float authored in RON to Fx bits (load-time only; the sim never sees floats).
fn bits(v: f32) -> i32 {
    (v * 4096.0).round() as i32
}

/// Build a [`Ruleset`] for `ids` (kind index = position in `ids`) from RON source.
pub fn load_ruleset(src: &str, ids: &[&str]) -> Result<Ruleset, ContentError> {
    let file: UnitsFile = ron::from_str(src).map_err(|e| ContentError::Parse(e.to_string()))?;
    let mut defs = Vec::with_capacity(ids.len());
    for id in ids {
        let u = file
            .units
            .iter()
            .find(|u| u.id == *id)
            .ok_or_else(|| ContentError::MissingUnit((*id).into()))?;
        let mut def = UnitDef::new(u.hp, u.dmg, bits(u.speed), bits(u.range));
        if let Some(ps) = u.projectile_speed {
            def = def.with_projectile(bits(ps));
        }
        defs.push(def);
    }
    let mut rules = Ruleset::new(defs);
    for (a, d, m) in &file.matrix {
        let (Some(ai), Some(di)) = (
            ids.iter().position(|x| x == a),
            ids.iter().position(|x| x == d),
        ) else {
            continue;
        };
        rules.set_multiplier(ai, di, Fx::from_bits(bits(*m)));
    }
    Ok(rules)
}

/// Troop cost per kind (index = position in `ids`) from RON source.
pub fn load_costs(src: &str, ids: &[&str]) -> Result<Vec<u32>, ContentError> {
    let file: UnitsFile = ron::from_str(src).map_err(|e| ContentError::Parse(e.to_string()))?;
    ids.iter()
        .map(|id| {
            file.units
                .iter()
                .find(|u| u.id == *id)
                .map(|u| u.cost)
                .ok_or_else(|| ContentError::MissingUnit((*id).into()))
        })
        .collect()
}

/// Costs of the Phase 1 kinds from `content/units.ron`.
pub fn phase1_costs() -> Result<Vec<u32>, ContentError> {
    load_costs(include_str!("../../../content/units.ron"), &PHASE1_KINDS)
}

/// The shipped roster (`content/units.ron`) restricted to the Phase 1 kinds.
pub fn phase1_ruleset() -> Result<Ruleset, ContentError> {
    load_ruleset(include_str!("../../../content/units.ron"), &PHASE1_KINDS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_builtin() {
        assert_eq!(phase1_ruleset().unwrap(), Ruleset::builtin());
    }

    #[test]
    fn costs_from_ron() {
        assert_eq!(phase1_costs().unwrap(), vec![10, 25, 18, 20]);
    }

    #[test]
    fn missing_unit_errors() {
        let r = load_ruleset(include_str!("../../../content/units.ron"), &["nope"]);
        assert!(matches!(r, Err(ContentError::MissingUnit(_))));
    }

    #[test]
    fn bad_ron_errors() {
        assert!(matches!(
            load_ruleset("(", &["circle"]),
            Err(ContentError::Parse(_))
        ));
    }

    #[test]
    fn matrix_from_ron() {
        let r = phase1_ruleset().unwrap();
        assert_eq!(r.multiplier(2, 0), Fx::from_bits(6144)); // triangle vs circle 1.5
        assert_eq!(r.multiplier(0, 0), Fx::ONE);
    }
}
