use std::{cell::Cell, collections::HashMap};

#[derive(Debug, Eq, Hash, PartialEq)]
pub struct CellCoords {
    pub row: usize,
    pub col: usize,
}

#[derive(Debug)]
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

    // TODO: Implement
    fn evaluate(&self) {}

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
        self.evaluate();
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
