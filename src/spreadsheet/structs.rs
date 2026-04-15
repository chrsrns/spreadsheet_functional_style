use std::collections::HashMap;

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
    pub cells: HashMap<CellCoords, CellValue>,
}

impl Spreadsheet {
    pub fn new() -> Self {
        Self {
            cells: HashMap::new(),
        }
    }
}

impl Default for Spreadsheet {
    fn default() -> Self {
        Spreadsheet::new()
    }
}
