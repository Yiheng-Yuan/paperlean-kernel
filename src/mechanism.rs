//! Exhaustive mechanism sets, interventions and independent validation.
//! A signed, ordered, saturating network is an explicit model assumption.
#![forbid(unsafe_code)]
use crate::fingerprint;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
const MAX: usize = 5;
type State = [i8; MAX];
type Result<T> = std::result::Result<T, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Study {
    schema: String,
    nodes: Vec<String>,
    lags: Vec<u8>,
    observations: Vec<Row>,
    designs: Vec<Design>,
    holdout: Vec<Row>,
    source: Source,
    assumptions: Vec<Premise>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    kind: String,
    label: String,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Premise {
    id: String,
    status: String,
    evidence: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    id: String,
    fix: BTreeMap<String, i8>,
    time: u8,
    values: Vec<Option<i8>>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Design {
    id: String,
    fix: BTreeMap<String, i8>,
    time: u8,
}
#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
struct Trial {
    fix: State,
    t: u8,
}
#[derive(Clone, Copy)]
struct Model {
    weights: [i8; 10],
    lag: u8,
}
fn valid(s: &str, n: usize) -> bool {
    !s.is_empty()
        && s.len() <= n
        && s.is_ascii()
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
        && !matches!(s, "prototype" | "constructor" | "__proto__")
}
fn check_trial(fix: &BTreeMap<String, i8>, t: u8, nodes: &[String]) -> Result<Trial> {
    if fix.is_empty() || fix.len() >= nodes.len() || t > 12 {
        return Err("invalid trial size or time".into());
    }
    let mut f = [0; MAX];
    for (key, w) in fix {
        let i = nodes
            .iter()
            .position(|s| s == key)
            .ok_or("unknown fixed node")?;
        if !matches!(*w, -1 | 1) {
            return Err("fixed value must be -1 or 1".into());
        }
        f[i] = *w;
    }
    Ok(Trial { fix: f, t })
}
fn masked(v: State, t: Trial, n: usize) -> Vec<Option<i8>> {
    (0..n)
        .map(|i| if t.fix[i] == 0 { Some(v[i]) } else { None })
        .collect()
}
fn observed(row: &Row, nodes: &[String]) -> Result<(Trial, State)> {
    let trial = check_trial(&row.fix, row.time, nodes)?;
    let mut state = trial.fix;
    if row.values.len() != nodes.len() {
        return Err("one value per node required".into());
    }
    for (i, value) in row.values.iter().enumerate() {
        match (trial.fix[i], *value) {
            (0, Some(v @ -1..=1)) => state[i] = v,
            (-1 | 1, None) => (),
            _ => {
                return Err(
                    "mask every fixed node with null, measure every other node in -1..1".into(),
                )
            }
        }
    }
    Ok((trial, state))
}
// Edge order for the base-3 graph encoding is target major, then source.
// Every edge goes forward. After n-1 steps all nodes have stabilized.
// Prior to that, each full delay gives one additional propagation step.
fn predict(m: Model, t: Trial, n: usize) -> State {
    let mut v = t.fix;
    let steps = if t.t == 0 {
        n - 1
    } else {
        (t.t / m.lag) as usize
    };
    for _ in 0..steps.min(n - 1) {
        let mut next = t.fix;
        for j in 1..n {
            if t.fix[j] != 0 {
                continue;
            }
            let mut z = 0i16;
            for i in 0..j {
                z += i16::from(m.weights[j * (j - 1) / 2 + i]) * i16::from(v[i]);
            }
            next[j] = z.clamp(-1, 1) as i8;
        }
        v = next;
    }
    v
}
// Separate recursive semantics on real time for cross-checking witnesses.
fn trace(m: Model, t: Trial, j: usize, time: i16) -> i8 {
    if time < 0 {
        return 0;
    }
    if t.fix[j] != 0 {
        return t.fix[j];
    }
    let mut sum = 0i16;
    for i in 0..j {
        sum += i16::from(m.weights[j * (j - 1) / 2 + i])
            * i16::from(trace(m, t, i, time - i16::from(m.lag)));
    }
    sum.clamp(-1, 1) as i8
}
fn verify(m: Model, t: Trial, n: usize) -> Result<()> {
    let result = predict(m, t, n);
    let when = if t.t == 0 { 12 } else { t.t as i16 };
    if (0..n).any(|i| trace(m, t, i, when) != result[i]) {
        return Err("semantics disagree".into());
    }
    Ok(())
}
fn layer(id: &str, status: &str, detail: &str) -> Value {
    json!({"id":id,"status":status,"detail":detail})
}
fn all_pairs(n: usize) -> u64 {
    (n as u64) * (n.saturating_sub(1) as u64) / 2
}

pub fn check(x: &Value) -> Result<Value> {
    let s: Study = serde_json::from_value(x.clone()).map_err(|e| e.to_string())?;
    let n = s.nodes.len();
    if s.schema != "paperlean/mechanism/1"
        || !(2..=5).contains(&n)
        || !s.nodes.iter().all(|v| valid(v, 12))
        || s.nodes.iter().collect::<BTreeSet<_>>().len() != n
    {
        return Err("expected 2..5 distinct ordered nodes in paperlean/mechanism/1".into());
    }
    if !matches!(s.lags.as_slice(), [1] | [2] | [1, 2]) {
        return Err("lags must be [1], [2] or [1,2]".into());
    }
    if !(1..=32).contains(&s.observations.len())
        || s.holdout.len() > 32
        || s.designs.len() > 64
        || s.assumptions.is_empty()
        || s.assumptions.len() > 16
    {
        return Err("expected observations, bounded designs and stated assumptions".into());
    }
    let mut names = BTreeSet::new();
    for a in &s.assumptions {
        if !valid(&a.id, 48)
            || !names.insert(a.id.clone())
            || !matches!(a.status.as_str(), "supported" | "assumed" | "challenged")
            || a.evidence.trim().is_empty()
            || a.evidence.len() > 1000
        {
            return Err("premise must have a unique id, status and evidence or limitation".into());
        }
    }
    if !matches!(s.source.kind.as_str(), "synthetic" | "observed")
        || s.source.label.trim().is_empty()
        || s.source.label.len() > 256
    {
        return Err("missing source".into());
    }
    let hash = fingerprint(&json!({"observations":x["observations"],"holdout":x["holdout"]}));
    let pinned = !s.source.sha256.is_empty();
    if pinned && hash != s.source.sha256 {
        return Err("measurement digest mismatch".into());
    }
    let policy = fingerprint(
        &json!({"schema":s.schema,"nodes":s.nodes,"lags":s.lags,"designs":x["designs"],"assumptions":x["assumptions"]}),
    );
    let mut ids = BTreeSet::new();
    let mut seen = BTreeSet::new();
    // Distinguish measurement times only when at least one allowed delay can
    // yield a different number of propagation steps. Avoid holdout aliases.
    let key = |q: Trial| {
        // Nodes before the first fixed input remain zero. Other fixed
        // nodes cannot be intermediate vertices on an effective path.
        let depth = q.fix[..n]
            .iter()
            .skip_while(|v| **v == 0)
            .filter(|v| **v == 0)
            .count();
        (
            q.fix,
            s.lags
                .iter()
                .map(|lag| {
                    if q.t == 0 {
                        depth
                    } else {
                        (q.t / lag) as usize
                    }
                    .min(depth)
                })
                .collect::<Vec<_>>(),
        )
    };
    let mut rows = Vec::new();
    let mut hold = Vec::new();
    for (data, dest) in [(&s.observations, &mut rows), (&s.holdout, &mut hold)] {
        for row in data {
            let (trial, v) = observed(row, &s.nodes)?;
            if !valid(&row.id, 48) || !ids.insert(&row.id) || !seen.insert(key(trial)) {
                return Err("repeated condition, holdout leak, or invalid id".into());
            }
            dest.push((trial, v));
        }
    }
    let mut choices = BTreeSet::new();
    let mut designs = Vec::new();
    let mut labels = BTreeSet::new();
    let mut distinct = BTreeSet::new();
    let mut ordered = s.designs.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|d| &d.id);
    for d in ordered {
        let t = check_trial(&d.fix, d.time, &s.nodes)?;
        if !valid(&d.id, 48) || !choices.insert(t) || !labels.insert(&d.id) {
            return Err("duplicate design or invalid id".into());
        }
        if seen.contains(&key(t)) || !distinct.insert(key(t)) {
            continue;
        }
        if !ids.insert(&d.id) {
            return Err("repeated design id".into());
        }
        designs.push((&d.id, t));
    }
    let pairs: Vec<_> = (1..n).flat_map(|j| (0..j).map(move |i| (i, j))).collect();
    let graph_count = 3usize.pow(pairs.len() as u32);
    let mut survivors = Vec::new();
    let mut graphs = 0;
    let mut lags = BTreeSet::new();
    let mut options = vec![BTreeSet::new(); pairs.len()];
    for mut code in 0..graph_count {
        let mut weights = [0; 10];
        for w in weights.iter_mut().take(pairs.len()) {
            *w = (code % 3) as i8 - 1;
            code /= 3;
        }
        let mut live = false;
        for &lag in &s.lags {
            let m = Model { weights, lag };
            if rows.iter().all(|&(t, v)| predict(m, t, n) == v) {
                survivors.push(m);
                lags.insert(lag);
                live = true;
            }
        }
        if live {
            graphs += 1;
            for (k, set) in options.iter_mut().enumerate() {
                set.insert(weights[k]);
            }
        }
    }
    let count = survivors.len();
    let per_lag = s
        .lags
        .iter()
        .map(|lag| json!({"lag":lag,"compatible":survivors.iter().filter(|m|m.lag==*lag).count()}))
        .collect::<Vec<_>>();
    let status = match count {
        0 => "incompatible",
        1 => "unique",
        _ => "ambiguous",
    };
    let mut ranked = Vec::new();
    for (id, t) in &designs {
        let mut bins = [0usize; 243];
        for &m in &survivors {
            let v = predict(m, *t, n);
            let key = v[..n].iter().fold(0usize, |z, &b| z * 3 + (b + 1) as usize);
            bins[key] += 1;
        }
        let worst = *bins.iter().max().unwrap_or(&0);
        let buckets = bins.iter().filter(|&&b| b > 0).count();
        let separated = all_pairs(count) - bins.iter().map(|b| all_pairs(*b)).sum::<u64>();
        ranked.push((worst, std::cmp::Reverse(separated), *id, buckets, *t));
    }
    ranked.sort();
    let best = ranked.first().map(|x| x.4);
    let mut demo = vec![];
    if let Some(first) = survivors.first() {
        demo.push(*first);
        // Prefer a graph difference and competing predictions on the top experiment.
        if let Some(other) = survivors.iter().skip(1).max_by_key(|&&m| {
            let split = best.is_some_and(|t| predict(m, t, n) != predict(*first, t, n));
            (split, m.weights != first.weights, m.lag == first.lag)
        }) {
            demo.push(*other)
        }
    }
    let mut recommendations = vec![];
    for (worst, sep, id, buckets, t) in &ranked {
        let predictions: Vec<_> = demo
            .iter()
            .map(|m| masked(predict(*m, *t, n), *t, n))
            .collect();
        recommendations.push(json!({"id":id,"worst":worst,"buckets":buckets,"separated":sep.0,"predictions":predictions}));
    }
    let mut witnesses = vec![];
    for m in &demo {
        for &(t, _) in rows.iter().chain(hold.iter()) {
            verify(*m, t, n)?
        }
        for &(_, t) in &designs {
            verify(*m, t, n)?
        }
        let edges: Vec<_> = pairs
            .iter()
            .enumerate()
            .filter_map(|(k, &(i, j))| {
                (m.weights[k] != 0)
                    .then(|| json!({"from":s.nodes[i],"to":s.nodes[j],"weight":m.weights[k]}))
            })
            .collect();
        witnesses.push(json!({"lag":m.lag,"edges":edges}))
    }
    let edges: Vec<_> = pairs
        .iter()
        .enumerate()
        .map(|(k, &(i, j))| json!({"from":s.nodes[i],"to":s.nodes[j],"options":options[k]}))
        .collect();
    let mut coverage = vec![0usize; hold.len()];
    let mut joint = 0;
    for &m in &survivors {
        let mut all = true;
        for (i, &(t, y)) in hold.iter().enumerate() {
            if predict(m, t, n) == y {
                coverage[i] += 1
            } else {
                all = false
            }
        }
        if all && !hold.is_empty() {
            joint += 1
        }
    }
    let scored: Vec<_> = coverage
        .iter()
        .enumerate()
        .map(|(k, &cover)| json!({"id":s.holdout[k].id,"cover":cover,"total":count}))
        .collect();
    let challenged = s.assumptions.iter().any(|a| a.status == "challenged");
    let split = ranked.first().is_some_and(|r| r.3 > 1);
    let layers=[
 layer("logic",if count==0{"failed"}else{"conditional"},"Finite consistency within the declared signed ordered model, not causal validity."),
 layer("program",if count==0{"unknown"}else{"checked"},"Iterative and recursive semantics agree on each displayed witness and requested condition. This is not compiler verification."),
 layer("data",if pinned{"checked"}else{"unknown"},"Shape, masks, duplicate trials and supplied digest only. No authentication of reality."),
 layer("assumptions",if challenged{"challenged"}else{"conditional"},"Evidence labels are supplied by the researcher. Reality is unverified."),
 layer("identifiability",status,"Exact enumeration. A single survivor is unique only within this finite hypothesis class."),
 layer("external",if hold.is_empty()||count==0{"unknown"}else if joint==0{"failed"}else{"limited"},"Held-out conditions never filter the fitted set. Joint coverage is a compatibility test, not a selection rule."),
 layer("falsifiability",if count==0{"unknown"}else if split{"testable"}else{"limited"},"Minimize the largest surviving group, then maximize separated unordered pairs. A tie uses the condition id.")
 ];
    // Stable target-major signed weight vector and lag, one pair per fixed-width row.
    let mut bytes = Vec::with_capacity(survivors.len() * (pairs.len() + 1));
    for m in &survivors {
        for i in 0..pairs.len() {
            bytes.push((m.weights[i] + 1) as u8);
        }
        bytes.push(m.lag);
    }
    Ok(
        json!({"kernel":"paperlean-kernel/2.1.0","policyHash":policy,"dataHash":hash,"setHash":crate::digest(&bytes),
 "status":status,"perLag":per_lag,"examined":graph_count*s.lags.len(),"compatible":count,"graphs":graphs,"lags":lags,
 "witnesses":witnesses,"edges":edges,"designs":recommendations,"holdout":scored,"jointCover":joint,"layers":layers,
 "externalValidity":"not_established","reality":"unverified","assumptionsChallenged":challenged}),
    )
}
