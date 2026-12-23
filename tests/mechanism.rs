//! Closed-form small graphs and a full-size count for the finite mechanism checker.
use paperlean_kernel::{dispatch, mechanism::check};
use serde_json::{json, Value};

fn study() -> Value {
    json!({
        "schema":"paperlean/mechanism/1",
        "nodes":["A","B"], "lags":[1,2],
        "observations":[{"id":"base","fix":{"A":1},"time":0,"values":[null,1]}],
        "holdout":[],
        "designs":[
            {"id":"sink","fix":{"B":1},"time":1},
            {"id":"positive","fix":{"A":1},"time":1},
            {"id":"negative","fix":{"A":-1},"time":1}
        ],
        "source":{"kind":"synthetic","label":"test","sha256":""},
        "assumptions":[{"id":"order","status":"assumed","evidence":"Fixed order A before B"}]
    })
}

fn statuses(report: &Value) -> Value {
    let layers = report["layers"].as_array().unwrap();
    assert_eq!(layers.len(), 7);
    let mut states = json!({});
    for layer in layers {
        let key = layer["id"].as_str().unwrap();
        assert!(states.get(key).is_none());
        states[key] = layer["status"].clone();
    }
    states
}

#[test]
fn steady_state_identifies_the_graph_but_not_the_lag() {
    let r = check(&study()).unwrap();
    assert_eq!(r["status"], "ambiguous");
    assert_eq!(r["examined"], 6);
    assert_eq!(r["compatible"], 2);
    assert_eq!(r["graphs"], 1);
    assert_eq!(r["lags"], json!([1, 2]));
    assert_eq!(
        r["perLag"],
        json!([{"lag":1,"compatible":1},{"lag":2,"compatible":1}])
    );
    assert_eq!(r["edges"], json!([{"from":"A","to":"B","options":[1]}]));
    assert_eq!(
        r["witnesses"],
        json!([
            {"lag":1,"edges":[{"from":"A","to":"B","weight":1}]},
            {"lag":2,"edges":[{"from":"A","to":"B","weight":1}]}
        ])
    );
    // Negating the input preserves the split. The design id breaks the tie.
    assert_eq!(
        r["designs"],
        json!([
            {"id":"negative","worst":1,"buckets":2,"separated":1,"predictions":[[null,-1],[null,0]]},
            {"id":"positive","worst":1,"buckets":2,"separated":1,"predictions":[[null,1],[null,0]]},
            {"id":"sink","worst":2,"buckets":1,"separated":0,"predictions":[[0,null],[0,null]]}
        ])
    );
    assert_eq!(
        statuses(&r),
        json!({"logic":"conditional","program":"checked","data":"unknown",
        "assumptions":"conditional","identifiability":"ambiguous","external":"unknown",
        "falsifiability":"testable"})
    );
    assert_eq!(r["jointCover"], 0);
    // SHA-256 over [2,1,2,2] in graph-major order.
    assert_eq!(
        r["setHash"],
        "3807b877c188174c23af8b119ef4ff023b7b82bdb72008f9f92eeaf964660f72"
    );
}

#[test]
fn early_zero_is_compatible_with_no_edge_or_a_slow_edge() {
    let mut s = study();
    s["observations"][0]["time"] = json!(1);
    s["observations"][0]["values"] = json!([null, 0]);
    let r = check(&s).unwrap();
    assert_eq!(r["compatible"], 4);
    assert_eq!(r["graphs"], 3);
    assert_eq!(
        r["perLag"],
        json!([{"lag":1,"compatible":1},{"lag":2,"compatible":3}])
    );
    assert_eq!(r["edges"][0]["options"], json!([-1, 0, 1]));
    assert_eq!(r["witnesses"].as_array().unwrap().len(), 2);
    assert_eq!(statuses(&r)["falsifiability"], "limited");
}

#[test]
fn transient_measurement_resolves_lag_but_does_not_validate_assumptions() {
    let mut s = study();
    s["observations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"positive","fix":{"A":1},"time":1,"values":[null,0]}));
    s["assumptions"][0]["status"] = json!("challenged");
    let r = check(&s).unwrap();
    assert_eq!(r["status"], "unique");
    assert_eq!(r["compatible"], 1);
    assert_eq!(r["graphs"], 1);
    assert_eq!(r["lags"], json!([2]));
    assert_eq!(
        r["perLag"],
        json!([{"lag":1,"compatible":0},{"lag":2,"compatible":1}])
    );
    assert_eq!(
        r["witnesses"],
        json!([{"lag":2,"edges":[{"from":"A","to":"B","weight":1}]}])
    );
    assert_eq!(r["assumptionsChallenged"], true);
    assert_eq!(statuses(&r)["assumptions"], "challenged");
    assert_eq!(statuses(&r)["falsifiability"], "limited");
    assert_eq!(r["externalValidity"], "not_established");
    assert_eq!(r["reality"], "unverified");
}

#[test]
fn contradiction_has_no_witness_and_no_vacuous_external_pass() {
    let mut s = study();
    s["observations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"contradiction","fix":{"A":1},"time":1,"values":[null,-1]}));
    s["holdout"] = json!([{"id":"reserved","fix":{"A":-1},"time":0,"values":[null,-1]}]);
    let r = check(&s).unwrap();
    assert_eq!(r["status"], "incompatible");
    assert_eq!(r["compatible"], 0);
    assert_eq!(r["graphs"], 0);
    assert_eq!(
        r["perLag"],
        json!([{"lag":1,"compatible":0},{"lag":2,"compatible":0}])
    );
    assert_eq!(r["lags"], json!([]));
    assert_eq!(r["witnesses"], json!([]));
    assert_eq!(r["edges"][0]["options"], json!([]));
    assert_eq!(
        r["setHash"],
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(r["holdout"], json!([{"id":"reserved","cover":0,"total":0}]));
    assert_eq!(r["jointCover"], 0);
    assert_eq!(
        statuses(&r),
        json!({"logic":"failed","program":"unknown","data":"unknown",
        "assumptions":"conditional","identifiability":"incompatible","external":"unknown",
        "falsifiability":"unknown"})
    );
    for d in r["designs"].as_array().unwrap() {
        assert_eq!(d["predictions"], json!([]));
        for k in ["worst", "separated", "buckets"] {
            assert_eq!(d[k], 0);
        }
    }
}

#[test]
fn row_coverage_does_not_imply_joint_coverage_or_select_a_model() {
    let mut s = study();
    let fitted = check(&s).unwrap();
    // Only lag 1 predicts the first observation. Only lag 2 predicts the second.
    s["holdout"] = json!([
        {"id":"left","fix":{"A":1},"time":1,"values":[null,1]},
        {"id":"right","fix":{"A":-1},"time":1,"values":[null,0]}
    ]);
    let crossed = check(&s).unwrap();
    assert_eq!(
        crossed["holdout"],
        json!([
            {"id":"left","cover":1,"total":2},{"id":"right","cover":1,"total":2}
        ])
    );
    assert_eq!(crossed["jointCover"], 0);
    assert_eq!(statuses(&crossed)["external"], "failed");
    assert_eq!(crossed["designs"].as_array().unwrap().len(), 1);
    assert_eq!(crossed["designs"][0]["id"], "sink");
    s["holdout"][1]["values"] = json!([null, -1]);
    let consistent = check(&s).unwrap();
    assert_eq!(consistent["jointCover"], 1);
    assert_eq!(statuses(&consistent)["external"], "limited");
    for k in [
        "policyHash",
        "setHash",
        "compatible",
        "graphs",
        "lags",
        "perLag",
        "edges",
        "witnesses",
    ] {
        assert_eq!(crossed[k], fitted[k], "{k}");
        assert_eq!(consistent[k], fitted[k], "{k}");
    }
    assert_eq!(crossed["designs"], consistent["designs"]);
    assert_ne!(crossed["dataHash"], consistent["dataHash"]);
}

#[test]
fn measurement_policy_and_model_hashes_bind_different_inputs() {
    let mut s = study();
    // SHA-256 of the canonical compact {holdout,observations} object.
    let pinned = "598b758769f162d87daaeda7680e8c60ec726c813e54be345d3fbb7191ba4bf0";
    s["source"]["sha256"] = json!(pinned);
    let original = check(&s).unwrap();
    assert_eq!(original["dataHash"], pinned);
    assert_eq!(statuses(&original)["data"], "checked");
    assert_eq!(original["reality"], "unverified");
    s["assumptions"][0]["evidence"] = json!("Revised rationale");
    let revised = check(&s).unwrap();
    assert_ne!(revised["policyHash"], original["policyHash"]);
    assert_eq!(revised["setHash"], original["setHash"]);
    assert_eq!(revised["dataHash"], original["dataHash"]);
    s["holdout"] = json!([{"id":"test","fix":{"A":-1},"time":0,"values":[null,-1]}]);
    assert_eq!(check(&s).unwrap_err(), "measurement digest mismatch");
    s["holdout"] = json!([]);
    s["observations"][0]["values"][1] = json!(0);
    assert_eq!(check(&s).unwrap_err(), "measurement digest mismatch");
}

#[test]
fn effective_depth_excludes_upstream_nodes_and_other_clamped_nodes() {
    let mut s = study();
    s["nodes"] = json!(["A", "B", "C", "D"]);
    s["observations"] = json!([{"id":"measured","fix":{"B":1,"D":-1},"time":2,
                              "values":[0,null,0,null]}]);
    // Only C can respond. One propagation round suffices for either lag.
    s["holdout"] = json!([{"id":"late","fix":{"D":-1,"B":1},"time":0,
                         "values":[0,null,0,null]}]);
    assert!(check(&s).unwrap_err().contains("repeated condition"));
    // At t=1 the slow model has not propagated yet, so this is a distinct condition.
    s["holdout"][0]["time"] = json!(1);
    let r = check(&s).unwrap();
    assert_eq!(r["examined"], 1458);
    assert_eq!(r["compatible"], 486);
    assert_eq!(r["graphs"], 243);
    assert_eq!(r["jointCover"], 486);
    s["lags"] = json!([1]);
    assert!(check(&s).unwrap_err().contains("repeated condition"));
}

#[test]
fn design_aliases_keep_the_smallest_id_and_hide_previously_measured_conditions() {
    let mut s = study();
    s["nodes"] = json!(["A", "B", "C"]);
    s["observations"] = json!([{"id":"a","fix":{"B":1},"time":2,"values":[0,null,1]}]);
    s["designs"] = json!([
        {"id":"used","fix":{"B":1},"time":0},
        {"id":"z","fix":{"B":-1},"time":2},
        {"id":"b","fix":{"B":-1},"time":0},
        {"id":"early","fix":{"B":-1},"time":1},
        {"id":"last","fix":{"C":1},"time":0},
        {"id":"end","fix":{"C":1},"time":1}
    ]);
    let r = check(&s).unwrap();
    let ids: Vec<&str> = r["designs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["early", "b", "end"]);
    assert_eq!(r["designs"][0]["separated"], 81);
    assert_eq!(r["designs"][0]["worst"], 9);
    // An exact duplicate is invalid even when its id differs.
    s["designs"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"exact","fix":{"B":-1},"time":1}));
    assert!(check(&s).unwrap_err().contains("duplicate design"));
}

#[test]
fn parser_rejects_repeated_keys_including_equivalent_json_escapes() {
    let input = study().to_string();
    assert_eq!(dispatch(2, input.as_bytes())["ok"], true);
    for (original, replacement) in [
        (r#""lags":[1,2]"#, r#""lags":[2],"lags":[1,2]"#),
        (r#""A":1"#, r#""A":1,"\u0041":1"#),
        (r#""sha256":"""#, r#""sha256":"","sha256":"""#),
        (r#""A":1"#, r#""A":1,"__proto__":0"#),
    ] {
        let malformed = input.replacen(original, replacement, 1);
        let r = dispatch(2, malformed.as_bytes());
        assert_eq!(r["ok"], false);
        assert!(
            r["error"]
                .as_str()
                .unwrap()
                .contains("duplicate or unsafe key"),
            "{r}"
        );
        assert!(r.get("data").is_none());
    }
    for token in ["1.0", "1e0"] {
        let malformed = input.replacen(r#""A":1"#, &format!(r#""A":{token}"#), 1);
        assert_eq!(
            dispatch(2, malformed.as_bytes())["error"],
            "integer tokens required"
        );
    }
}

#[test]
fn strict_input_masks_times_and_names() {
    for (path, bad) in [
        ("/nodes", json!(["A", "A"])),
        ("/lags", json!([2, 1])),
        ("/lags", json!([1, 1])),
        ("/observations", json!([])),
        ("/observations/0/fix", json!({"Z":1})),
        ("/observations/0/fix", json!({"A":0})),
        ("/observations/0/fix", json!({"A":1,"B":-1})),
        ("/observations/0/values", json!([1, 1])),
        ("/observations/0/values", json!([null, null])),
        ("/observations/0/values", json!([null, 2])),
        ("/observations/0/time", json!(13)),
        ("/assumptions/0/evidence", json!(" ")),
        ("/designs/0/id", json!("positive")),
    ] {
        let mut s = study();
        *s.pointer_mut(path).unwrap() = bad;
        assert!(check(&s).is_err(), "{path}");
    }
    let mut s = study();
    s["observations"][0]["extra"] = json!(true);
    assert!(check(&s).unwrap_err().contains("unknown field"));
}

#[test]
fn full_family_pair_count_exceeds_u32_without_wrapping() {
    let mut s = study();
    s["nodes"] = json!(["A", "B", "C", "D", "E"]);
    // A fixed sink cannot inform any upstream edge.
    s["observations"] = json!([{"id":"base","fix":{"E":-1},"time":1,"values":[0,0,0,0,null]}]);
    s["designs"] = json!([{"id":"probe","fix":{"A":1},"time":0}]);
    let r = check(&s).unwrap();
    assert_eq!(r["examined"], 118_098);
    assert_eq!(r["graphs"], 59_049);
    assert_eq!(r["compatible"], 118_098);
    assert_eq!(
        r["perLag"],
        json!([{"lag":1,"compatible":59049},{"lag":2,"compatible":59049}])
    );
    // Cross-checked by topological evaluation for each of the 3^10 graphs.
    assert_eq!(r["designs"][0]["buckets"], 81);
    assert_eq!(r["designs"][0]["worst"], 1860);
    assert_eq!(r["designs"][0]["separated"], 6_884_327_808u64);
    assert_eq!(
        r["setHash"],
        "c0874160f96e13dce9968f04489cf2af5cb12910c70fef4cdc5a00b56098381e"
    );
}
