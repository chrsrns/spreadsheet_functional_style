use std::collections::{HashMap, HashSet};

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
    // dependency_graph: maps a cell to all cells that depend on it
    // e.g., if C1 depends on A1 and B1, then A1 -> {C1}, B1 -> {C1}
    dependency_graph: HashMap<CellCoords, HashSet<CellCoords>>,
}

impl Spreadsheet {
    pub fn new() -> Self {
        Self {
            cells: HashMap::new(),
            evaled_cells: HashMap::new(),
            dependency_graph: HashMap::new(),
        }
    }

    // Parse a formula string to extract cell references (e.g., "=A1+B2" -> [A1, B2])
    fn extract_cell_references(formula: &str) -> Vec<CellCoords> {
        use a1_notation::{A1, RangeOrCell};
        use regex::Regex;
        use std::str::FromStr;

        // Match patterns like A1, B2, Z100, etc.
        let re = Regex::new(r"[A-Z]+[0-9]+").unwrap();
        let mut refs = Vec::new();

        for cap in re.captures_iter(formula) {
            let cell_ref = cap.get(0).unwrap().as_str();
            // Parse A1 notation to coords using a1_notation
            if let Ok(a1) = A1::from_str(cell_ref)
                && let RangeOrCell::Cell(address) = a1.reference
            {
                refs.push(CellCoords {
                    row: address.row.y + 1, // a1_notation is 0-indexed, we use 1-indexed
                    col: address.column.x + 1,
                });
            }
        }

        refs
    }

    // Collect a cell and all cells that depend on it (transitively)
    fn collect_affected_cells(
        coords: CellCoords,
        dependency_graph: &HashMap<CellCoords, HashSet<CellCoords>>,
        affected: &mut HashSet<CellCoords>,
    ) {
        affected.insert(coords);

        // Get all cells that depend on this one
        if let Some(dependents) = dependency_graph.get(&coords) {
            for dependent in dependents {
                // Only collect if not already visited (prevents cycles)
                if !affected.contains(dependent) {
                    Self::collect_affected_cells(*dependent, dependency_graph, affected);
                }
            }
        }
    }

    // Invalidate a cell and all cells that depend on it (transitively)
    // Returns a new evaled_cells HashMap with the specified cells removed
    fn invalidate_cell_and_dependents(
        coords: CellCoords,
        evaled_cells: &HashMap<CellCoords, CellValue>,
        dependency_graph: &HashMap<CellCoords, HashSet<CellCoords>>,
    ) -> HashMap<CellCoords, CellValue> {
        let mut new_evaled = evaled_cells.clone();
        let mut to_remove = vec![coords];
        let mut visited = HashSet::new();

        while let Some(current) = to_remove.pop() {
            if visited.contains(&current) {
                continue;
            }
            visited.insert(current);
            new_evaled.remove(&current);

            if let Some(dependents) = dependency_graph.get(&current) {
                for dependent in dependents {
                    if !visited.contains(dependent) {
                        to_remove.push(*dependent);
                    }
                }
            }
        }

        new_evaled
    }

    fn evaluate_cell(
        coords: CellCoords,
        cells: &HashMap<CellCoords, CellValue>,
        evaled_cells: &HashMap<CellCoords, CellValue>,
        evaluating_stack: &mut HashSet<CellCoords>,
    ) -> Option<CellValue> {
        use evalexpr::{ContextWithMutableVariables, HashMapContext, Value, eval_with_context};

        // Check for cycle (self-reference or circular dependency)
        if evaluating_stack.contains(&coords) {
            // Return the original formula to break the cycle
            return cells.get(&coords).cloned();
        }

        // Check if already evaluated (avoid infinite recursion)
        if let Some(evaled) = evaled_cells.get(&coords) {
            return Some(evaled.clone());
        }

        // Mark this cell as being evaluated
        evaluating_stack.insert(coords);

        let unevaluated_cell_value = cells.get(&coords)?.clone();

        match unevaluated_cell_value {
            CellValue::Formula(formula) => {
                let expression = formula.trim_start_matches('=');
                let mut context = HashMapContext::new();

                // Extract only the dependencies of this specific formula
                let dependencies = Self::extract_cell_references(&formula);

                for dep_coords in dependencies {
                    let var_name =
                        a1_notation::cell(dep_coords.col - 1, dep_coords.row - 1).to_string();

                    // Get the dependency value (evaluated if it's a formula)
                    if let Some(dep_value) = cells.get(&dep_coords) {
                        match dep_value {
                            CellValue::Number(n) => {
                                context.set_value(var_name, Value::Float(*n)).ok()?;
                            }
                            CellValue::String(s) => {
                                context.set_value(var_name, Value::String(s.clone())).ok()?;
                            }
                            CellValue::Formula(_) => {
                                // Recursively evaluate only the specific dependency
                                if let Some(dependency_result) = Self::evaluate_cell(
                                    dep_coords,
                                    cells,
                                    evaled_cells,
                                    evaluating_stack,
                                ) {
                                    match dependency_result {
                                        CellValue::Number(n) => {
                                            context.set_value(var_name, Value::Float(n)).ok()?;
                                        }
                                        CellValue::String(s) => {
                                            context.set_value(var_name, Value::String(s)).ok()?;
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            CellValue::Empty => {}
                        }
                    }
                }

                // Evaluate the current formula
                match eval_with_context(expression, &context) {
                    Ok(Value::Float(n)) => {
                        let result = CellValue::Number(n);
                        evaluating_stack.remove(&coords);
                        Some(result)
                    }
                    Ok(Value::Int(n)) => {
                        let result = CellValue::Number(n as f64);
                        evaluating_stack.remove(&coords);
                        Some(result)
                    }
                    _ => {
                        evaluating_stack.remove(&coords);
                        Some(CellValue::Formula(formula.clone())) // Return original if evaluation fails
                    }
                }
            }
            _ => {
                evaluating_stack.remove(&coords);
                Some(unevaluated_cell_value) // Non-formula cells return as-is
            }
        }
    }

    pub fn set_cell_value(self, coords: CellCoords, raw_val: String) -> Self {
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

        // Collect all affected cells
        let mut affected = HashSet::new();
        Self::collect_affected_cells(coords, &self.dependency_graph, &mut affected);

        // Remove old dependencies for this cell (if it was a formula before)
        let mut new_dependency_graph = self.dependency_graph.clone();
        if let Some(CellValue::Formula(old_formula)) = self.cells.get(&coords) {
            let old_deps = Self::extract_cell_references(old_formula);
            for dep in old_deps {
                if let Some(deps) = new_dependency_graph.get_mut(&dep) {
                    deps.remove(&coords);
                }
            }
        }

        // Add new dependencies if this is a formula
        if let CellValue::Formula(formula) = &cell_value {
            let new_deps = Self::extract_cell_references(formula);
            for dep in new_deps {
                new_dependency_graph.entry(dep).or_default().insert(coords);
            }
        }

        // Invalidate this cell and all its dependents
        let new_evaled_cells =
            Self::invalidate_cell_and_dependents(coords, &self.evaled_cells, &new_dependency_graph);

        // Insert the new cell value
        let mut new_cells = self.cells;
        new_cells.insert(coords, cell_value);

        // Re-evaluate all affected cells
        let mut final_evaled = new_evaled_cells;
        let mut evaluating_stack = HashSet::new();
        for affected_coord in affected {
            if let Some(result) = Self::evaluate_cell(
                affected_coord,
                &new_cells,
                &final_evaled,
                &mut evaluating_stack,
            ) {
                final_evaled.insert(affected_coord, result);
            }
        }

        Spreadsheet {
            cells: new_cells,
            evaled_cells: final_evaled,
            dependency_graph: new_dependency_graph,
        }
    }

    pub fn clear_cells(self) -> Self {
        Spreadsheet {
            cells: HashMap::new(),
            evaled_cells: HashMap::new(),
            dependency_graph: HashMap::new(),
        }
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
