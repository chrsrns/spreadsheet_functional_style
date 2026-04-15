mod spreadsheet;

use a1_notation::{A1, RangeOrCell};
use std::{
    io::{self, Write},
    str::FromStr,
};

use crate::spreadsheet::{
    actions::{Action, transition},
    structs::{CellValue, Spreadsheet},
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
                            Some(Action::UpdateCellXY(row, col, cell_val))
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
    println!("\nCurrent State: {:?}", state.cells);
}
