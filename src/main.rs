mod spreadsheet;

use a1_notation::{A1, RangeOrCell};
use std::{
    io::{self, Write},
    str::FromStr,
};

use crate::spreadsheet::{
    actions::{Action, transition},
    structs::{CellCoords, CellValue, Spreadsheet},
};

fn main() {
    let mut state = Spreadsheet::new();

    println!("--- Reactive Spreadsheet Engine ---");
    println!("Commands: set <coord> <value> | clear | quit");

    loop {
        print!("> ");
        io::stdout().flush().unwrap();

        let mut input = String::new();
        io::stdin().read_line(&mut input).unwrap();
        let parts: Vec<&str> = input.split_whitespace().collect();

        // 1. Parse the Action (The "Driver")
        let action = match parts.as_slice() {
            ["set", coord, val] => {
                let cell_val = val
                    .parse::<f64>()
                    .map(CellValue::Number)
                    .unwrap_or(CellValue::String(val.to_string()));

                let a1 = A1::from_str(coord);

                match a1 {
                    Ok(a1_unwrapped) => {
                        let a1_ref = a1_unwrapped.reference;

                        if let RangeOrCell::Cell(address) = a1_ref {
                            let (row, col) = (address.row.y, address.column.x);
                            Some(Action::UpdateCellXY(row + 1, col + 1, cell_val))
                        } else {
                            None
                        }
                    }
                    Err(_) => None,
                }
            }
            ["clear"] => Some(Action::ClearBoard),
            ["quit"] => break,
            _ => {
                println!("Unknown command");
                None
            }
        };

        // 2. Evolve the State (The "Engine")
        if let Some(act) = action {
            state = transition(state, act);
            render(&state);
        }
    }
}

fn render(state: &Spreadsheet) {
    let coords = state.cells.keys();
    let (max_row, max_col) = coords
        .map(|c| (c.row, c.col))
        .fold((0, 0), |(mr, mc), (r, c)| (mr.max(r), mc.max(c)));

    println!("\nCurrent State: {:?}", state.cells);

    println!("Max row: {}, Max col: {}", max_row, max_col);
    println!("----");
    for row in 1..=max_row {
        for col in 1..=max_col {
            let current_cell = state.cells.get(&CellCoords { row, col });

            let cell_value = match current_cell {
                Some(value) => format!("[{:?}]", value),
                None => "[ ]".to_string(),
            };
            print!("{} ", cell_value);
        }
        println!("\n----");
    }
}
