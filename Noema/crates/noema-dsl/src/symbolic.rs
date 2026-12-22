//! Local opt-in symbolic authoring extension. It accepts a closed expression tree
//! and returns elementary mathematics before the scene reaches the solver.
use noema_math::Expr;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};

const WORKER: &str = include_str!("../../../py/math_symbolic.py");
static ENGINE: OnceLock<Mutex<Option<Worker>>> = OnceLock::new();
struct Worker {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}
impl Worker {
    fn start(exe: &std::ffi::OsStr) -> Result<Self, String> {
        let mut child = Command::new(exe)
            .args(["-u", "-c", WORKER])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot launch symbolic worker: {e}"))?;
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Ok(Self {
            child,
            input,
            output,
        })
    }
    fn request(&mut self, request: &Value) -> Result<String, String> {
        writeln!(self.input, "{request}")
            .and_then(|_| self.input.flush())
            .map_err(|e| e.to_string())?;
        let mut line = String::new();
        if self
            .output
            .read_line(&mut line)
            .map_err(|e| e.to_string())?
            == 0
        {
            return Err(
                "symbolic worker exited; install sympy and blake3 in the selected interpreter"
                    .into(),
            );
        }
        Ok(line)
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn encode(e: &Expr) -> Value {
    match e {
        Expr::Number(n) => json!(["number", n]),
        Expr::Symbol(s) => json!(["symbol", s]),
        Expr::Binary(op, a, b) => json!([op, encode(a), encode(b)]),
        Expr::Call(f, x) => json!([f, encode(x)]),
    }
}
fn decode(v: &Value) -> Result<String, String> {
    let nodes = v.as_array().ok_or("invalid symbolic result")?;
    let tag = nodes
        .first()
        .and_then(Value::as_str)
        .ok_or("invalid symbolic operator")?;
    match (tag, &nodes[1..]) {
        ("number", [n]) => n
            .as_f64()
            .filter(|x| x.is_finite())
            .map(|n| n.to_string())
            .ok_or("invalid number".into()),
        ("symbol", [s]) => s
            .as_str()
            .filter(|x| !x.is_empty() && x.chars().all(|c| c.is_alphanumeric() || c == '_'))
            .map(str::to_owned)
            .ok_or("invalid symbol".into()),
        ("+" | "-" | "*" | "/" | "^", [a, b]) => {
            Ok(format!("({} {tag} {})", decode(a)?, decode(b)?))
        }
        ("sin" | "cos" | "tan" | "sqrt" | "exp" | "log" | "ln", [x]) => {
            Ok(format!("{tag}({})", decode(x)?))
        }
        _ => Err("unsupported symbolic result".into()),
    }
}
pub fn transform(op: &str, e: &Expr, variable: &str) -> Result<String, String> {
    let python = std::env::var_os("NOEMA_SYMPY_PYTHON")
        .ok_or("symbolic extension needs NOEMA_SYMPY_PYTHON with sympy and blake3 installed")?;
    let request = json!({"op":op,"expression":encode(e),"variable":variable});
    let mut engine = ENGINE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map_err(|_| "symbolic worker interrupted")?;
    if engine.is_none() {
        *engine = Some(Worker::start(&python)?);
    }
    let line = match engine.as_mut().unwrap().request(&request) {
        Ok(v) => v,
        Err(e) => {
            *engine = None;
            return Err(e);
        }
    };
    let result: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
    if let Some(e) = result.get("error").and_then(Value::as_str) {
        return Err(e.to_owned());
    }
    decode(&result["result"])
}
