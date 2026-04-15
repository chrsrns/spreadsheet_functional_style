use crate::spreadsheet::structs::{CellCoords, CellValue, Spreadsheet};

pub enum Action {
    UpdateCellXY(usize, usize, CellValue), // (Coordinate, New Value)
    ClearBoard,
}

pub fn transition(current_state: Spreadsheet, action: Action) -> Spreadsheet {
    let mut next_state = current_state;

    match action {
        Action::UpdateCellXY(row, col, value) => {
            next_state.cells.insert(CellCoords { row, col }, value);
        }
        Action::ClearBoard => {
            next_state.cells.clear();
        }
    }

    next_state
}
