//! Bounded checker for paperlean/program/1.
//!
//! The wire decoder must reject duplicate JSON keys and non-integer tokens
//! before producing a Value. This module revalidates the whole decoded shape,
//! binds variables once, then runs only typed operations. Range bounds apply
//! to search; they are never promoted to premises of an unbounded theorem.
#![forbid(unsafe_code)]

use serde_json::{json, Value};

type Checked<T> = Result<T, String>;
const MAX_VARS: usize = 6;
const MAX_ROWS: u32 = 1_000_000;
const OUT: usize = MAX_VARS;
type Row = [i64; MAX_VARS + 1];

fn fields(value: &Value, names: &[&str]) -> Checked<()> {
    let obj = value.as_object().ok_or("Expected an object")?;
    if obj.len() != names.len() || names.iter().any(|&name| !obj.contains_key(name)) {
        return Err(format!("Expected exactly {}", names.join(", ")));
    }
    Ok(())
}

fn identifier<'a>(value: &'a Value, used: &mut Vec<&'a str>) -> Checked<&'a str> {
    let id = value.as_str().ok_or("Expected an identifier")?;
    if id.len() > 24
        || !id.starts_with(|c: char| c.is_ascii_alphabetic())
        || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        || matches!(id, "out" | "constructor" | "prototype" | "__proto__")
        || used.contains(&id)
    {
        return Err("Invalid, reserved or duplicate identifier".into());
    }
    used.push(id);
    Ok(id)
}

fn integer(value: &Value) -> Checked<i64> {
    value
        .as_i64()
        .filter(|x| (-10_000..=10_000).contains(x))
        .ok_or_else(|| "Expected an integer between -10000 and 10000".into())
}

struct Variable<'a> {
    name: &'a str,
    lo: i64,
    hi: i64,
    observable: bool,
}

enum Expr {
    Constant(i64),
    Read(usize),
    Abs(Box<Expr>),
    Div(Box<Expr>, i64),
    Binary(Binary, Box<Expr>, Box<Expr>),
}

enum Binary {
    Add,
    Sub,
    Min,
    Max,
}
enum Relation {
    Eq,
    Lt,
    Le,
}

enum Predicate {
    And(Box<Predicate>, Box<Predicate>),
    Or(Box<Predicate>, Box<Predicate>),
    Compare(Relation, Expr, Expr),
}

impl Expr {
    fn eval(&self, row: &Row) -> Checked<i64> {
        // The parser produces only slots in 0..=MAX_VARS. The interval
        // bounds also bound all arithmetic, but do not rely on that for safety.
        let result = match self {
            Self::Constant(n) => Some(*n),
            Self::Read(index) => row.get(*index).copied(),
            Self::Abs(x) => x.eval(row)?.checked_abs(),
            // Positive literal denominator, so Euclidean quotient is floor.
            Self::Div(x, d) => x.eval(row)?.checked_div_euclid(*d),
            Self::Binary(op, a, b) => {
                let (x, y) = (a.eval(row)?, b.eval(row)?);
                match op {
                    Binary::Add => x.checked_add(y),
                    Binary::Sub => x.checked_sub(y),
                    Binary::Min => Some(x.min(y)),
                    Binary::Max => Some(x.max(y)),
                }
            }
        };
        result.ok_or_else(|| "Invalid slot or arithmetic overflow".into())
    }
}

impl Predicate {
    fn eval(&self, row: &Row) -> Checked<bool> {
        Ok(match self {
            Self::And(a, b) => a.eval(row)? && b.eval(row)?,
            Self::Or(a, b) => a.eval(row)? || b.eval(row)?,
            Self::Compare(rel, a, b) => {
                let (x, y) = (a.eval(row)?, b.eval(row)?);
                match rel {
                    Relation::Eq => x == y,
                    Relation::Lt => x < y,
                    Relation::Le => x <= y,
                }
            }
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Program,
    Premise,
    Goal,
}

// Each goal is a separate tree. Its node budget includes all terms inside
// comparisons, including the literal denominator of a division.
struct Compiler<'a> {
    vars: &'a [Variable<'a>],
    scope: Scope,
    remaining: usize,
    uses_output: bool,
}

impl<'a> Compiler<'a> {
    fn new(vars: &'a [Variable<'a>], scope: Scope) -> Self {
        Self {
            vars,
            scope,
            remaining: 127,
            uses_output: false,
        }
    }

    fn charge(&mut self, depth: usize) -> Checked<()> {
        if depth > 16 || self.remaining == 0 {
            return Err("Expression limit exceeded".into());
        }
        self.remaining -= 1;
        Ok(())
    }

    fn expression(&mut self, value: &Value, depth: usize) -> Checked<Expr> {
        self.charge(depth)?;
        if let Some(name) = value.as_str() {
            if name == "out" && self.scope == Scope::Goal {
                self.uses_output = true;
                return Ok(Expr::Read(OUT));
            }
            let index = self
                .vars
                .iter()
                .position(|v| v.name == name && (self.scope != Scope::Program || v.observable))
                .ok_or("Unknown or forbidden reference")?;
            return Ok(Expr::Read(index));
        }
        let Some(args) = value.as_array() else {
            return integer(value).map(Expr::Constant);
        };
        let [op, x, y] = args.as_slice() else {
            if let [op, x] = args.as_slice() {
                if op == "abs" {
                    return Ok(Expr::Abs(Box::new(self.expression(x, depth + 1)?)));
                }
            }
            return Err("Invalid integer expression or arity".into());
        };
        let left = Box::new(self.expression(x, depth + 1)?);
        let op = match op.as_str() {
            Some("add") => Binary::Add,
            Some("sub") => Binary::Sub,
            Some("min") => Binary::Min,
            Some("max") => Binary::Max,
            Some("div") => {
                self.charge(depth + 1)?;
                let d = integer(y)?;
                if d <= 0 {
                    return Err("Division needs a positive literal divisor".into());
                }
                return Ok(Expr::Div(left, d));
            }
            _ => return Err("Invalid integer operation".into()),
        };
        let right = Box::new(self.expression(y, depth + 1)?);
        Ok(Expr::Binary(op, left, right))
    }

    fn predicate(&mut self, value: &Value, depth: usize) -> Checked<Predicate> {
        self.charge(depth)?;
        let [op, a, b] = value.as_array().ok_or("Expected predicate")?.as_slice() else {
            return Err("Predicate needs two operands".into());
        };
        let rel = match op.as_str() {
            Some("and" | "or") => {
                // Validate both branches before any short-circuit evaluation.
                let x = Box::new(self.predicate(a, depth + 1)?);
                let y = Box::new(self.predicate(b, depth + 1)?);
                return Ok(if op == "and" {
                    Predicate::And(x, y)
                } else {
                    Predicate::Or(x, y)
                });
            }
            Some("eq") => Relation::Eq,
            Some("lt") => Relation::Lt,
            Some("le") => Relation::Le,
            _ => return Err("Invalid predicate operator".into()),
        };
        let x = self.expression(a, depth + 1)?;
        let y = self.expression(b, depth + 1)?;
        Ok(Predicate::Compare(rel, x, y))
    }
}

fn values(vars: &[Variable], row: &Row) -> Value {
    let entries = vars
        .iter()
        .zip(row)
        .map(|(var, &n)| (var.name.to_owned(), Value::from(n)));
    Value::Object(entries.collect())
}

/// Check a parsed {spec, program} request. Empty admissible populations
/// are errors. "first" follows declaration order for both variables and goals.
pub fn check(request: &Value) -> Checked<Value> {
    fields(request, &["spec", "program"])?;
    let spec = &request["spec"];
    fields(spec, &["schema", "vars", "assume", "goals"])?;
    if spec["schema"] != "paperlean/program/1" {
        return Err("Unsupported program schema".into());
    }
    let declarations = spec["vars"].as_array().ok_or("Expected variable list")?;
    let goals = spec["goals"].as_array().ok_or("Expected goal list")?;
    if !(1..=MAX_VARS).contains(&declarations.len()) || !(1..=8).contains(&goals.len()) {
        return Err("Expected 1–6 variables and 1–8 goals".into());
    }
    let mut used = Vec::new();
    let mut vars = Vec::new();
    let mut total = 1_u32;
    for item in declarations {
        fields(item, &["id", "lo", "hi", "role"])?;
        let name = identifier(&item["id"], &mut used)?;
        let observable = match item["role"].as_str() {
            Some("input") => true,
            Some("latent") => false,
            _ => return Err("Invalid variable role".into()),
        };
        let lo = integer(&item["lo"])?;
        let hi = integer(&item["hi"])?;
        // Both endpoints are within ±10000.
        if lo > hi {
            return Err("Inverted variable interval".into());
        }
        let width = u32::try_from(hi - lo + 1).map_err(|_| "Invalid interval")?;
        total = total
            .checked_mul(width)
            .filter(|&n| n <= MAX_ROWS)
            .ok_or("Search budget exceeded")?;
        vars.push(Variable {
            name,
            lo,
            hi,
            observable,
        });
    }
    if !vars.iter().any(|v| v.observable) {
        return Err("An observed input is required".into());
    }
    let program = Compiler::new(&vars, Scope::Program).expression(&request["program"], 1)?;
    let premise = Compiler::new(&vars, Scope::Premise).predicate(&spec["assume"], 1)?;
    let mut tests = Vec::new();
    for goal in goals {
        fields(goal, &["id", "assert"])?;
        let id = identifier(&goal["id"], &mut used)?;
        let mut compiler = Compiler::new(&vars, Scope::Goal);
        let predicate = compiler.predicate(&goal["assert"], 1)?;
        if !compiler.uses_output {
            return Err("Each goal must reference out".into());
        }
        tests.push((id, predicate, 0_u32));
    }

    // Increment from the last slot so the rightmost variable varies fastest.
    // Stats are bounded by total <= MAX_ROWS. Output is never an input slot.
    let mut row = [0_i64; MAX_VARS + 1];
    for (slot, var) in row.iter_mut().zip(&vars) {
        *slot = var.lo;
    }
    let (mut eligible, mut failed) = (0_u32, 0_u32);
    let (mut first, mut example) = (None, None);
    for _ in 0..total {
        if premise.eval(&row)? {
            eligible += 1;
            if example.is_none() {
                example = Some(values(&vars, &row));
            }
            row[OUT] = program.eval(&row)?;
            let mut bad = false;
            for (name, test, failures) in &mut tests {
                if !test.eval(&row)? {
                    *failures += 1;
                    bad = true;
                    if first.is_none() {
                        first = Some(
                            json!({"id": *name, "values": values(&vars, &row), "out": row[OUT]}),
                        );
                    }
                }
            }
            if bad {
                failed += 1;
            }
        }
        for (slot, var) in row.iter_mut().zip(&vars).rev() {
            if *slot < var.hi {
                *slot += 1;
                break;
            }
            *slot = var.lo;
        }
    }
    let example = example.ok_or("Vacuous domain: no input satisfies the assumptions")?;
    let counts: Vec<_> = tests
        .into_iter()
        .map(|(id, _, n)| json!({"id":id,"failed":n}))
        .collect();
    Ok(json!({"example":example,"summary":{
        "total":total,"eligible":eligible,"failed":failed,"goals":counts,"first":first
    }}))
}
