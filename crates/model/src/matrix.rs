//! A test's `matrix` (D1314): one cell per combination of its vars' literal values, the first var
//! outermost. A cell binds its values as `${var.<name>}` at the test's `vars` level.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::one_line;

/// The most vars a matrix takes (V2223).
pub const MATRIX_VARS: usize = 8;

/// The most cells a matrix makes (V2223).
pub const MATRIX_CELLS: usize = 64;

/// `matrix:` on a test: each var's values, as written.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Matrix {
    /// Each var's literal scalar values, in written order.
    #[serde(serialize_with = "crate::json_text::out", deserialize_with = "crate::json_text::read")]
    pub vars: IndexMap<String, Vec<Value>>,
}

impl Matrix {
    /// How many cells it makes: the product of its lists' lengths, saturating.
    #[must_use]
    pub fn cells(&self) -> u32 {
        let product = self
            .vars
            .values()
            .try_fold(1_u32, |product, values| product.checked_mul(u32::try_from(values.len()).unwrap_or(u32::MAX)));
        product.unwrap_or(u32::MAX)
    }

    /// The position of each var's value in cell `index`, the first var outermost.
    fn positions(&self, index: u32) -> Option<Vec<usize>> {
        if index >= self.cells() {
            return None;
        }
        let mut rest = usize::try_from(index).ok()?;
        let mut positions = vec![0; self.vars.len()];
        for (slot, values) in positions.iter_mut().zip(self.vars.values()).rev() {
            *slot = rest % values.len();
            rest /= values.len();
        }
        Some(positions)
    }

    /// The values cell `index` binds, by var name; `None` past the last cell.
    #[must_use]
    pub fn cell(&self, index: u32) -> Option<Map<String, Value>> {
        let positions = self.positions(index)?;
        let pairs = self.vars.iter().zip(positions);
        pairs.map(|((name, values), at)| values.get(at).map(|value| (name.clone(), value.clone()))).collect()
    }

    /// Cell `index` as reports name it, `model=gpt-6 · temperature=0`, each value on one line.
    #[must_use]
    pub fn label(&self, index: u32) -> Option<String> {
        let cell = self.cell(index)?;
        let parts: Vec<String> =
            cell.iter().map(|(name, value)| format!("{name}={}", one_line(&scalar_text(value)))).collect();
        Some(parts.join(" · "))
    }

    /// The cell whose values equal `values`, every var named.
    #[must_use]
    pub fn find(&self, values: &Map<String, Value>) -> Option<u32> {
        (0..self.cells()).find(|&index| self.cell(index).is_some_and(|cell| &cell == values))
    }

    /// Cell `index` with the vars `partial` names set to its values: a baseline cell (D1310).
    #[must_use]
    pub fn replaced(&self, index: u32, partial: &IndexMap<String, Value>) -> Option<u32> {
        let mut cell = self.cell(index)?;
        for (name, value) in partial {
            *cell.get_mut(name)? = value.clone();
        }
        self.find(&cell)
    }

    /// The cells whose var `name` holds `text`, compared as text (D1316); `None` when `name` is
    /// not a matrix var.
    #[must_use]
    pub fn narrowed(&self, name: &str, wanted: &str) -> Option<Vec<u32>> {
        self.vars.get(name)?;
        let holds = |cell: &Map<String, Value>| cell.get(name).is_some_and(|value| scalar_text(value) == wanted);
        Some((0..self.cells()).filter(|&index| self.cell(index).is_some_and(|cell| holds(&cell))).collect())
    }
}

/// A scalar as `--var` and a label write it: text bare, anything else as JSON.
#[must_use]
pub fn scalar_text(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_owned)
}

#[cfg(test)]
#[path = "matrix_tests.rs"]
mod tests;
