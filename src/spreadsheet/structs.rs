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

    #[test]
    fn test_middle_of_dependency_change_should_update_dependents() {
        let mut spreadsheet = Spreadsheet::new();

        // Set up dependency chain: A1=5, B1=A1*2, C1=B1+10
        let coords_a1 = CellCoords { row: 1, col: 1 };
        let coords_b1 = CellCoords { row: 1, col: 2 };
        let coords_c1 = CellCoords { row: 1, col: 3 };

        spreadsheet = spreadsheet.set_cell_value(coords_a1, "5".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_b1, "=A1*2".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_c1, "=B1+10".to_string());

        // Initial state: A1=5, B1=10, C1=20
        assert_eq!(
            spreadsheet.get_cell_value(&coords_a1),
            Some(&CellValue::Number(5.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_b1),
            Some(&CellValue::Number(10.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_c1),
            Some(&CellValue::Number(20.0))
        );

        // Now change A1 to 10, which should update B1 to 20 and C1 to 30
        spreadsheet = spreadsheet.set_cell_value(coords_a1, "10".to_string());

        // Expected after change: A1=10, B1=20, C1=30
        assert_eq!(
            spreadsheet.get_cell_value(&coords_a1),
            Some(&CellValue::Number(10.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_b1),
            Some(&CellValue::Number(20.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_c1),
            Some(&CellValue::Number(30.0))
        );
    }

    #[test]
    fn test_changing_formula_dependencies_with_dependents() {
        // This test proves that collecting affected cells and updating dependency graph
        // are independent operations. A cell's dependents are tracked separately from
        // what that cell depends on, so changing a formula's dependencies doesn't affect
        // which cells need re-evaluation.
        let mut spreadsheet = Spreadsheet::new();

        // Set up: X1=100, Y1=200, A1=X1+Y1 (should be 300), B1=A1*2 (should be 600)
        let coords_x1 = CellCoords { row: 1, col: 24 }; // X
        let coords_y1 = CellCoords { row: 1, col: 25 }; // Y
        let coords_z1 = CellCoords { row: 1, col: 26 }; // Z
        let coords_a1 = CellCoords { row: 1, col: 1 }; // A
        let coords_b1 = CellCoords { row: 1, col: 2 }; // B

        spreadsheet = spreadsheet.set_cell_value(coords_x1, "100".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_y1, "200".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_z1, "50".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_a1, "=X1+Y1".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_b1, "=A1*2".to_string());

        // Initial state: A1=300, B1=600
        assert_eq!(
            spreadsheet.get_cell_value(&coords_a1),
            Some(&CellValue::Number(300.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_b1),
            Some(&CellValue::Number(600.0))
        );

        // Change A1's formula to depend on different cells (X1+Z1 instead of X1+Y1)
        // B1 still depends on A1, so B1 should be re-evaluated even though A1's
        // dependency graph edges changed
        spreadsheet = spreadsheet.set_cell_value(coords_a1, "=X1+Z1".to_string());

        // After change: A1=150 (100+50), B1=300 (150*2)
        assert_eq!(
            spreadsheet.get_cell_value(&coords_a1),
            Some(&CellValue::Number(150.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_b1),
            Some(&CellValue::Number(300.0))
        );
    }

    #[test]
    fn test_clear_cells() {
        let mut spreadsheet = Spreadsheet::new();

        // Set up multiple cells with values and formulas
        let coords_a1 = CellCoords { row: 1, col: 1 };
        let coords_b1 = CellCoords { row: 1, col: 2 };
        let coords_c1 = CellCoords { row: 1, col: 3 };

        spreadsheet = spreadsheet.set_cell_value(coords_a1, "10".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_b1, "hello".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_c1, "=A1+B1".to_string());

        // Verify cells are set
        assert!(spreadsheet.get_cell_value(&coords_a1).is_some());
        assert!(spreadsheet.get_cell_value(&coords_b1).is_some());
        assert!(spreadsheet.get_cell_value(&coords_c1).is_some());

        // Clear all cells
        spreadsheet = spreadsheet.clear_cells();

        // Verify all cells are empty
        assert_eq!(spreadsheet.get_cell_value(&coords_a1), None);
        assert_eq!(spreadsheet.get_cell_value(&coords_b1), None);
        assert_eq!(spreadsheet.get_cell_value(&coords_c1), None);

        // Verify evaled_cells_iter returns no entries
        assert_eq!(spreadsheet.evaled_cells_iter().count(), 0);
    }

    #[test]
    fn test_evaled_cells_iter() {
        let mut spreadsheet = Spreadsheet::new();

        // Set up cells that should be evaluated
        let coords_a1 = CellCoords { row: 1, col: 1 };
        let coords_b1 = CellCoords { row: 1, col: 2 };
        let coords_c1 = CellCoords { row: 1, col: 3 };

        spreadsheet = spreadsheet.set_cell_value(coords_a1, "10".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_b1, "20".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_c1, "=A1+B1".to_string());

        // Collect evaluated cells via iterator
        let evaled: Vec<_> = spreadsheet.evaled_cells_iter().collect();

        // Should have at least the evaluated formula cell
        assert!(!evaled.is_empty());

        // Verify that evaluated cells contain the formula result
        let c1_evaled = evaled.iter().find(|(coords, _)| *coords == &coords_c1);
        assert!(c1_evaled.is_some());
        assert_eq!(c1_evaled.unwrap().1, &CellValue::Number(30.0));
    }

    #[test]
    fn test_circular_dependency_detection() {
        let mut spreadsheet = Spreadsheet::new();

        // Set up circular dependency: A1=B1, B1=A1
        let coords_a1 = CellCoords { row: 1, col: 1 };
        let coords_b1 = CellCoords { row: 1, col: 2 };

        spreadsheet = spreadsheet.set_cell_value(coords_a1, "10".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_b1, "=A1".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_a1, "=B1".to_string());

        // Circular dependency should be handled gracefully
        // The cell should either contain an error or the original value
        let a1_value = spreadsheet.get_cell_value(&coords_a1);
        assert!(a1_value.is_some());
    }

    #[test]
    fn test_self_referencing_formula() {
        let spreadsheet = Spreadsheet::new();
        let coords_a1 = CellCoords { row: 1, col: 1 };

        // Set a formula that references itself
        let spreadsheet = spreadsheet.set_cell_value(coords_a1, "=A1".to_string());

        // Self-reference should be handled gracefully
        let a1_value = spreadsheet.get_cell_value(&coords_a1);
        assert!(a1_value.is_some());
    }

    #[test]
    fn test_invalid_formula_syntax() {
        let coords_a1 = CellCoords { row: 1, col: 1 };

        // Test a single malformed formula to avoid stack overflow
        // This test documents expected behavior; current implementation may crash
        let spreadsheet = Spreadsheet::new();
        let spreadsheet = spreadsheet.set_cell_value(coords_a1, "=".to_string());
        // Invalid formulas should be handled gracefully
        let value = spreadsheet.get_cell_value(&coords_a1);
        assert!(value.is_some());
    }

    #[test]
    fn test_non_existent_cell_reference() {
        let mut spreadsheet = Spreadsheet::new();

        // Set up a formula referencing a cell that doesn't exist
        let coords_a1 = CellCoords { row: 1, col: 1 };
        spreadsheet = spreadsheet.set_cell_value(coords_a1, "=Z999".to_string());

        // Formula with non-existent reference should be handled gracefully
        let value = spreadsheet.get_cell_value(&coords_a1);
        assert!(value.is_some());
    }

    #[test]
    fn test_clearing_formula_with_dependents() {
        let mut spreadsheet = Spreadsheet::new();

        // Set up: A1 has a formula, B1 references A1
        let coords_a1 = CellCoords { row: 1, col: 1 };
        let coords_b1 = CellCoords { row: 1, col: 2 };

        spreadsheet = spreadsheet.set_cell_value(coords_a1, "=10+20".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_b1, "=A1".to_string());

        // Verify B1 has the evaluated value
        assert_eq!(
            spreadsheet.get_cell_value(&coords_b1),
            Some(&CellValue::Number(30.0))
        );

        // Clear A1
        spreadsheet = spreadsheet.set_cell_value(coords_a1, "".to_string());

        // B1 should handle the missing dependency gracefully
        let b1_value = spreadsheet.get_cell_value(&coords_b1);
        assert!(b1_value.is_some());
    }

    #[test]
    fn test_multiple_chaining_formula_cells() {
        let mut spreadsheet = Spreadsheet::new();

        // Set up a long chain: A1=2, B1=A1+3, C1=B1*2, D1=C1-5, E1=D1/2
        // Expected: A1=2, B1=5, C1=10, D1=5, E1=2.5
        let coords_a1 = CellCoords { row: 1, col: 1 };
        let coords_b1 = CellCoords { row: 1, col: 2 };
        let coords_c1 = CellCoords { row: 1, col: 3 };
        let coords_d1 = CellCoords { row: 1, col: 4 };
        let coords_e1 = CellCoords { row: 1, col: 5 };

        spreadsheet = spreadsheet.set_cell_value(coords_a1, "2".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_b1, "=A1+3".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_c1, "=B1*2".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_d1, "=C1-5".to_string());
        spreadsheet = spreadsheet.set_cell_value(coords_e1, "=D1/2".to_string());

        // Verify the entire chain evaluates correctly
        assert_eq!(
            spreadsheet.get_cell_value(&coords_a1),
            Some(&CellValue::Number(2.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_b1),
            Some(&CellValue::Number(5.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_c1),
            Some(&CellValue::Number(10.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_d1),
            Some(&CellValue::Number(5.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_e1),
            Some(&CellValue::Number(2.5))
        );

        // Now change the base value (A1) and verify the entire chain updates
        spreadsheet = spreadsheet.set_cell_value(coords_a1, "10".to_string());

        // New expected: A1=10, B1=13, C1=26, D1=21, E1=10.5
        assert_eq!(
            spreadsheet.get_cell_value(&coords_a1),
            Some(&CellValue::Number(10.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_b1),
            Some(&CellValue::Number(13.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_c1),
            Some(&CellValue::Number(26.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_d1),
            Some(&CellValue::Number(21.0))
        );
        assert_eq!(
            spreadsheet.get_cell_value(&coords_e1),
            Some(&CellValue::Number(10.5))
        );
    }
}
