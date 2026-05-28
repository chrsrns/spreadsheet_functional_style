use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub struct CellCoords {
    pub row: usize,
    pub col: usize,
}

#[derive(Debug, PartialEq, Clone)]
pub enum CellValue {
    Empty,
    Number(f64),
    String(String),
    Formula(String), // e.g., "=A1 + B2"
}

#[derive(Debug)]
pub struct Spreadsheet {
    cells: HashMap<CellCoords, CellValue>,
    evaled_cells: HashMap<CellCoords, CellValue>,
}

impl Spreadsheet {
    pub fn new() -> Self {
        Self {
            cells: HashMap::new(),
            evaled_cells: HashMap::new(),
        }
    }

    fn evaluate_cell(&mut self, coords: CellCoords) -> Option<CellValue> {
        use evalexpr::{ContextWithMutableVariables, HashMapContext, Value, eval_with_context};

        // Check if already evaluated (avoid infinite recursion)
        // NOTE: Won't this cause an evaluated cell to never be re-evaluated even after
        //       its underlying formula changes?
        if let Some(evaled) = self.evaled_cells.get(&coords) {
            return Some(evaled.clone());
        }

        let unevaluated_cell_value = self.cells.get(&coords)?.clone();

        match unevaluated_cell_value {
            CellValue::Formula(formula) => {
                let expression = formula.trim_start_matches('=');
                let mut context = HashMapContext::new();

                // Build context with all non-formula cells
                let cells_to_process: Vec<(CellCoords, CellValue)> = self
                    .cells
                    .iter()
                    .filter(|(other_coords, _)| *other_coords != &coords)
                    .map(|(c, v)| (*c, v.clone()))
                    .collect();

                for (other_coords, other_value) in cells_to_process {
                    let var_name =
                        a1_notation::cell(other_coords.col - 1, other_coords.row - 1).to_string();
                    match other_value {
                        CellValue::Number(n) => {
                            context.set_value(var_name, Value::Float(n)).ok()?;
                        }
                        CellValue::String(s) => {
                            context.set_value(var_name, Value::String(s)).ok()?;
                        }
                        CellValue::Formula(_) => {
                            // Recursively evaluate formula dependencies
                            if let Some(dependency_result) = self.evaluate_cell(other_coords) {
                                if let CellValue::Number(n) = dependency_result {
                                    context.set_value(var_name, Value::Float(n)).ok()?;
                                }
                            }
                        }
                        CellValue::Empty => {} // Skip empty cells
                    }
                }

                // Evaluate the current formula
                match eval_with_context(expression, &context) {
                    Ok(Value::Float(n)) => {
                        let result = CellValue::Number(n);
                        self.evaled_cells.insert(coords, result.clone());
                        Some(result)
                    }
                    Ok(Value::Int(n)) => {
                        let result = CellValue::Number(n as f64);
                        self.evaled_cells.insert(coords, result.clone());
                        Some(result)
                    }
                    _ => Some(CellValue::Formula(formula.clone())), // Return original if evaluation fails
                }
            }
            _ => Some(unevaluated_cell_value), // Non-formula cells return as-is
        }
    }

    pub fn set_cell_value(mut self, coords: CellCoords, raw_val: String) -> Self {
        // Parse String to CellValue
        // If empty or blank, parse as `CellValue::Empty`
        // If parse-able to an `f64`, parse as `CellValue::Number`
        // If starts with "=", parse as `CellValue::Formula`
        // Otherwise, parse as `CellValue::String`
        let cell_value = match raw_val.trim() {
            "" => CellValue::Empty,
            _ => {
                if let Ok(num) = raw_val.trim().parse::<f64>() {
                    CellValue::Number(num)
                } else if raw_val.starts_with('=') {
                    CellValue::Formula(raw_val.trim().to_string())
                } else {
                    CellValue::String(raw_val.trim().to_string())
                }
            }
        };

        self.cells.insert(coords, cell_value);
        self.evaluate_cell(coords);
        self
    }

    pub fn clear_cells(mut self) -> Self {
        self.cells.clear();
        self.evaled_cells.clear();
        self
    }

    pub fn get_cell_value(&self, coords: &CellCoords) -> Option<&CellValue> {
        self.evaled_cells
            .get(coords)
            .or_else(|| self.cells.get(coords))
    }

    pub fn evaled_cells_iter(&self) -> impl Iterator<Item = (&CellCoords, &CellValue)> {
        self.cells
            .iter()
            .filter(|(coords, _)| !self.evaled_cells.contains_key(*coords))
            .chain(self.evaled_cells.iter())
    }
}

impl Default for Spreadsheet {
    fn default() -> Self {
        Spreadsheet::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cell_set_and_get() {
        let spreadsheet = Spreadsheet::new();
        let coords = CellCoords { row: 1, col: 1 };
        let spreadsheet = spreadsheet.set_cell_value(coords, "42".to_string());
        assert_eq!(
            spreadsheet.get_cell_value(&coords),
            Some(&CellValue::Number(42.0))
        );
    }

    #[test]
    fn test_cell_parsing() {
        let spreadsheet = Spreadsheet::new();
        let coords = CellCoords { row: 1, col: 1 };

        // Test that numbers are stored and can be retrieved
        let spreadsheet = spreadsheet.set_cell_value(coords, "42".to_string());
        assert_eq!(
            spreadsheet.get_cell_value(&coords),
            Some(&CellValue::Number(42.0))
        );

        // Test that strings are stored and can be retrieved
        let coords2 = CellCoords { row: 1, col: 2 };
        let spreadsheet = spreadsheet.set_cell_value(coords2, "hello".to_string());
        assert_eq!(
            spreadsheet.get_cell_value(&coords2),
            Some(&CellValue::String("hello".to_string()))
        );

        // Test that formulas are stored and can be retrieved
        let coords3 = CellCoords { row: 1, col: 3 };
        let spreadsheet = spreadsheet.set_cell_value(coords3, "=A1+B1".to_string());
        assert_eq!(
            spreadsheet.get_cell_value(&coords3),
            Some(&CellValue::Formula("=A1+B1".to_string()))
        );

        // Test that empty values are handled
        let coords4 = CellCoords { row: 1, col: 4 };
        let spreadsheet = spreadsheet.set_cell_value(coords4, "".to_string());
        assert_eq!(
            spreadsheet.get_cell_value(&coords4),
            Some(&CellValue::Empty)
        );

        // Test that whitespace-only values are treated as empty
        let coords5 = CellCoords { row: 1, col: 5 };
        let spreadsheet = spreadsheet.set_cell_value(coords5, "   ".to_string());
        assert_eq!(
            spreadsheet.get_cell_value(&coords5),
            Some(&CellValue::Empty)
        );
    }

    #[test]
    fn test_simple_formula_evaluation() {
        let mut spreadsheet = Spreadsheet::new();

        // Set up cells: A1=10, B1=20, C1=A1+B1 (should evaluate to 30)
        let coords_a1 = CellCoords { row: 1, col: 1 };
        let coords_b1 = CellCoords { row: 1, col: 2 };
        let coords_c1 = CellCoords { row: 1, col: 3 };

        spreadsheet = spreadsheet.set_cell_value(coords_a1, "10".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_b1, "20".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_c1, "=10+20".to_string());

        // After evaluation, C1 should contain the evaluated result (30)
        assert_eq!(
            spreadsheet.get_cell_value(&coords_c1),
            Some(&CellValue::Number(30.0))
        );
    }

    #[test]
    fn test_formula_referencing_other_formulas() {
        let mut spreadsheet = Spreadsheet::new();

        // Set up cells: A1=5, B1=10, C1=A1*2 (should be 10), D1=B1+C1 (should be 20)
        let coords_a1 = CellCoords { row: 1, col: 1 };
        let coords_b1 = CellCoords { row: 1, col: 2 };
        let coords_c1 = CellCoords { row: 1, col: 3 };
        let coords_d1 = CellCoords { row: 1, col: 4 };

        spreadsheet = spreadsheet.set_cell_value(coords_a1, "5".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_b1, "10".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_c1, "=A1*2".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_d1, "=B1+C1".to_string());

        // C1 should evaluate A1*2 = 5*2 = 10
        assert_eq!(
            spreadsheet.get_cell_value(&coords_c1),
            Some(&CellValue::Number(10.0))
        );

        // D1 should evaluate B1+C1 = 10+10 = 20
        assert_eq!(
            spreadsheet.get_cell_value(&coords_d1),
            Some(&CellValue::Number(20.0))
        );
    }
}
