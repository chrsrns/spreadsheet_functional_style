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
