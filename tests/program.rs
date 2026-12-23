use paperlean_kernel::program::check;
use serde_json::{json, Value};

fn request() -> Value {
    json!({
        "spec": {
            "schema":"paperlean/program/1",
            "vars":[
                {"id":"x","role":"input","lo":-3,"hi":2},
                {"id":"s","role":"latent","lo":-1,"hi":1}
            ],
            "assume":["le","x","s"],
            "goals":[
                {"id":"pos","assert":["le",0,"out"]},
                {"id":"band","assert":["le",-1,"out"]},
                {"id":"zero","assert":["eq",0,"out"]}
            ]
        },
        "program":["div","x",2]
    })
}

#[test]
fn floors_negative_division_and_counts_a_row_once() {
    let r = check(&request()).unwrap();
    assert_eq!(
        r,
        json!({
            "example":{"x":-3,"s":-1},
            "summary":{"total":18,"eligible":12,"failed":9,
                "first":{"id":"pos","values":{"x":-3,"s":-1},"out":-2},
                "goals":[{"id":"pos","failed":9},{"id":"band","failed":3},{"id":"zero","failed":9}]
            }
        })
    );
}

#[test]
fn first_example_can_differ_from_the_first_counterexample() {
    let mut r = request();
    r["spec"]["assume"] = json!(["lt", "s", "x"]);
    r["spec"]["goals"] = json!([
        {"id":"lower","assert":["le",-3,"out"]},
        {"id":"strict","assert":["lt","out",1]}
    ]);
    r["program"] = json!([
        "max",
        "x",
        ["min", ["abs", ["sub", 0, "x"]], ["add", "x", 0]]
    ]);
    let hit = check(&r).unwrap();
    assert_eq!(hit["example"], json!({"x":0,"s":-1}));
    assert_eq!(hit["summary"]["eligible"], 6);
    assert_eq!(hit["summary"]["failed"], 5);
    assert_eq!(
        hit["summary"]["first"],
        json!({"id":"strict","values":{"x":1,"s":-1},"out":1})
    );
}

#[test]
fn never_expose_latent_inputs_or_evaluate_empty_premises() {
    let mut r = request();
    for op in [
        json!("s"),
        json!("out"),
        json!("unknown"),
        json!(["min", 0, "s"]),
        json!(["div", "x", 0]),
        json!(["div", 1, -2]),
        json!(["div", 1, "x"]),
        json!(["div", 1, ["add", 1, 1]]),
        json!(["abs", 1, 2]),
        json!(["plus", 1, 2]),
        json!(["lt", 0, 1]),
        json!([]),
        json!([1, 1, 1]),
        json!({}),
        json!(false),
        json!(null),
        json!(10001),
        json!(-10001),
        json!(1.0),
        json!(1.5),
    ] {
        r["program"] = op;
        assert!(
            check(&r).is_err(),
            "accepted invalid program {}",
            r["program"]
        );
    }
    r["program"] = json!(1);
    for premise in [
        json!(["eq", 1, 2]),
        json!(["eq", "x", "out"]),
        json!(["or", ["eq", 0, 0], ["eq", "out", "s"]]),
        json!(["eq", "x", false]),
        json!(["or", 0, 1]),
        json!(["add", 1, 1]),
        json!("s"),
    ] {
        r["spec"]["assume"] = premise;
        assert!(check(&r).is_err());
    }
}

#[test]
fn output_reference_is_mandatory_and_nested_predicates_work() {
    let mut r = request();
    r["spec"]["goals"] = json!([{"id":"one","assert":["le","x","s"]}]);
    assert!(check(&r).is_err());
    r["spec"]["goals"][0]["assert"] = json!([
        "and",
        ["le", "x", "s"],
        ["or", ["eq", "out", 0], ["lt", "out", 0]]
    ]);
    let result = check(&r).unwrap();
    assert_eq!(result["summary"]["failed"], 0);
    assert!(result["summary"]["first"].is_null());
}

#[test]
fn reject_extra_fields_name_collisions_and_wrong_types() {
    for path in ["", "/spec", "/spec/vars/0", "/spec/goals/0"] {
        let mut r = request();
        r.pointer_mut(path).unwrap()["approved"] = json!(true);
        assert!(check(&r).is_err(), "accepted extra field at {path}");
    }
    for name in [
        "",
        "_",
        "out",
        "constructor",
        "prototype",
        "__proto__",
        "x",
        "s",
        "band",
        "a\n",
        "é",
        "a b",
        "a123456789012345678901234",
    ] {
        let mut r = request();
        r["spec"]["goals"][0]["id"] = json!(name);
        assert!(check(&r).is_err(), "accepted name {name}");
    }
    for (path, x) in [
        ("/spec/schema", json!("paperlean/program/2")),
        ("/spec/vars/1/id", json!("x")),
        ("/spec/vars/0/role", json!("latent")),
        ("/spec/vars/1/role", json!("truth")),
        ("/spec/vars/0/hi", json!(-4)),
        ("/spec/vars/0/hi", json!(10001)),
        ("/spec/vars/0/hi", json!(true)),
        ("/spec/vars/0/lo", json!(-1.2)),
        ("/spec/vars/0/id", json!(3)),
        ("/spec/vars", json!([])),
        ("/spec/goals", json!([])),
        ("/spec/goals/0", json!({"id":"ok"})),
    ] {
        let mut r = request();
        *r.pointer_mut(path).unwrap() = x;
        assert!(check(&r).is_err(), "accepted invalid field {path}");
    }
}

#[test]
fn tree_budgets_count_all_nodes_including_denominators() {
    let mut r = request();
    let mut expr = json!(1);
    for _ in 1..16 {
        expr = json!(["abs", expr]);
    }
    r["program"] = expr.clone();
    assert!(check(&r).is_ok());
    r["program"] = json!(["abs", expr]);
    assert!(check(&r).is_err());

    // 31 binary additions, 32 divisions, 32 numerator and 32 divisor literals.
    let mut full = json!(["div", 1, 2]);
    for _ in 0..5 {
        full = json!(["add", full, full]);
    }
    r["program"] = full.clone();
    assert!(check(&r).is_ok());
    r["program"] = json!(["abs", full]);
    assert!(check(&r).is_err());
}

#[test]
fn domain_budget_inclusive_and_last_variable_really_varies() {
    let mut r = request();
    r["spec"]["vars"] = json!([
        {"id":"x","role":"input","lo":0,"hi":999},
        {"id":"s","role":"latent","lo":0,"hi":999}
    ]);
    r["spec"]["assume"] = json!(["and", ["eq", "x", 999], ["eq", "s", 999]]);
    let result = check(&r).unwrap();
    assert_eq!(result["summary"]["total"], 1_000_000);
    assert_eq!(result["summary"]["eligible"], 1);
    assert_eq!(result["example"], json!({"s":999,"x":999}));
    r["spec"]["vars"][0]["hi"] = json!(1000);
    assert!(check(&r).is_err());
}

#[test]
fn six_variables_and_eight_goals_are_supported() {
    let mut r = request();
    r["spec"]["vars"] = json!((0..6)
        .map(|i| json!({"id":format!("p{i}"),"role":"input","lo":i,"hi":i}))
        .collect::<Vec<_>>());
    r["spec"]["assume"] = json!(["lt", "p0", "p1"]);
    r["spec"]["goals"] = json!((0..8)
        .map(|i| json!({"id":format!("q{i}"),"assert":["eq","out",["sub","p5","p1"]]}))
        .collect::<Vec<_>>());
    r["program"] = json!("p4");
    assert_eq!(check(&r).unwrap()["summary"]["failed"], 0);
    r["spec"]["goals"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"q8","assert":["eq","out",0]}));
    assert!(check(&r).is_err());
    r["spec"]["goals"].as_array_mut().unwrap().pop();
    r["spec"]["vars"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"p6","role":"input","lo":1,"hi":1}));
    assert!(check(&r).is_err());
}
