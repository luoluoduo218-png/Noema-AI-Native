//! JSON Lines adapter for differential tests of production scalar routines.
use noema_math::{eigen2, eigenvalues, line_intersection, nice_matrix, Expr};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{self, BufRead};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Query {
    Catalogue {
        index: usize,
    },
    Eigen {
        matrix: Vec<Vec<f64>>,
    },
    Curve {
        expression: String,
        x: f64,
    },
    Intersection {
        p: [f64; 2],
        u: [f64; 2],
        q: [f64; 2],
        v: [f64; 2],
    },
}
fn run(line: &str) -> Result<Value, String> {
    let q: Query = serde_json::from_str(line).map_err(|e| e.to_string())?;
    match q {
        Query::Catalogue { index } => {
            let a = nice_matrix("all", index)?;
            Ok(json!({"matrix":a,"eigen":eigen2(a)?}))
        }
        Query::Eigen { matrix } => Ok(json!(eigenvalues(&matrix)?)),
        Query::Curve { expression, x } => {
            let e = Expr::parse(&expression)?;
            let vars = BTreeMap::from([("x".into(), x)]);
            Ok(json!({"value":e.eval(&vars)?,"slope":e.derivative("x").eval(&vars)?}))
        }
        Query::Intersection { p, u, q, v } => Ok(json!(line_intersection(p, u, q, v)?)),
    }
}
fn main() {
    for line in io::stdin().lock().lines() {
        let v = line.map_err(|e| e.to_string()).and_then(|s| run(&s));
        println!(
            "{}",
            match v {
                Ok(result) => json!({"result":result}),
                Err(error) => json!({"error":error}),
            }
        );
    }
}
