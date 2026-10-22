//! bash-AST spike: lower the corpus through ltk_ast.so (bash 5.2's parser)
//! and through brush-parser, with the same lowering (../../src/lower.rs),
//! and compare both with the Go oracle.
//!
//!   ltk-shell-ast-spike corpus <corpus.jsonl> <details.jsonl>
//!   ltk-shell-ast-spike one            (stdin: one command; prints both lowerings)
//!   ltk-shell-ast-spike bench <corpus.jsonl> <n-spawn>
#[path = "../../../src/cand_brush.rs"]
mod cand_brush;
#[path = "../../../src/lower.rs"]
mod lower;
#[path = "../../../src/neutral.rs"]
mod neutral;

mod bashast;
mod cand_bash;

use serde_json::{Value, json};
use std::time::{Duration, Instant};

fn bash_lower(srv: &mut bashast::Server, src: &str, fix: bool) -> (Result<Value, String>, Value, cand_bash::Stats) {
    let env = lower::base_env();
    let raw = match srv.parse(src) {
        Ok(v) => v,
        Err(e) => return (Err(e), Value::Null, Default::default()),
    };
    let cv = cand_bash::Conv::new(fix);
    let r = cv.script(&raw).map(|n| lower::lower(&n, &env).to_json());
    let st = cv.stats.borrow().clone();
    (r, raw, st)
}

fn brush_lower(src: &str) -> Result<Value, String> {
    let env = lower::base_env();
    std::panic::catch_unwind(|| cand_brush::convert_src(src).map(|n| lower::lower(&n, &env).to_json()))
        .unwrap_or_else(|_| Err("PANIC".into()))
}

fn main() {
    std::panic::set_hook(Box::new(|_| {}));
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(|s| s.as_str()) {
        Some("one") => {
            let mut src = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut src).unwrap();
            let mut srv = bashast::Server::start().unwrap();
            for fix in [false, true] {
                let (r, raw, st) = bash_lower(&mut srv, &src, fix);
                if !fix {
                    println!("bash-raw: {raw}");
                }
                println!("bash{}: {:?} {:?}", if fix { "+heredoc" } else { "" }, r.map(|v| v.to_string()), st);
            }
            println!("brush: {:?}", brush_lower(&src).map(|v| v.to_string()));
        }
        Some("corpus") => corpus(&a[2], &a[3]),
        Some("bench") => bench(&a[2], a[3].parse().unwrap()),
        _ => eprintln!("usage: corpus <corpus.jsonl> <details.jsonl> | one | bench <corpus.jsonl> <n>"),
    }
}

#[derive(Default)]
struct Tally {
    parsed: usize,
    rej_go_acc: usize,
    acc_go_rej: usize,
    eq: usize,
    ne: usize,
    err_go_acc: usize,
}

fn corpus(path: &str, details: &str) {
    let corpus: Vec<Value> = std::fs::read_to_string(path).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let mut srv = bashast::Server::start().unwrap();
    let names = ["bash-builtin", "bash+heredoc", "brush-parser"];
    let mut t: Vec<Tally> = names.iter().map(|_| Tally::default()).collect();
    let mut stats = cand_bash::Stats::default();
    let mut out = vec![];
    for case in &corpus {
        let src = case["src"].as_str().unwrap();
        let go_ok = case["ok"].as_bool().unwrap();
        let (b, raw, st) = bash_lower(&mut srv, src, false);
        let (bf, _, _) = bash_lower(&mut srv, src, true);
        stats.sub_text_mismatch += st.sub_text_mismatch;
        stats.sub_missing += st.sub_missing;
        stats.word_parse_fail += st.word_parse_fail;
        let bash_parsed = raw["ok"] == Value::Bool(true);
        let br = brush_lower(src);
        let brush_parsed = cand_brush::parse(src).is_ok();
        let mut row = json!({"src": src, "go_ok": go_ok, "want": case["ir"], "bash_parsed": bash_parsed, "brush_parsed": brush_parsed});
        for (i, (r, parsed)) in [(&b, bash_parsed), (&bf, bash_parsed), (&br, brush_parsed)].into_iter().enumerate() {
            let tl = &mut t[i];
            if parsed {
                tl.parsed += 1;
            }
            if go_ok && !parsed {
                tl.rej_go_acc += 1;
            }
            if !go_ok && parsed {
                tl.acc_go_rej += 1;
            }
            let key = ["bash", "bashfix", "brush"][i];
            match r {
                Ok(ir) => {
                    if go_ok {
                        if *ir == case["ir"] { tl.eq += 1 } else { tl.ne += 1 }
                    }
                    row[key] = ir.clone();
                    row[format!("{key}_eq")] = json!(go_ok && *ir == case["ir"]);
                }
                Err(e) => {
                    if go_ok && parsed {
                        tl.err_go_acc += 1;
                    }
                    row[key] = json!({"error": e});
                    row[format!("{key}_eq")] = json!(false);
                }
            }
        }
        if !bash_parsed || row["bash_eq"] != json!(true) {
            row["bash_raw"] = raw;
        }
        out.push(row);
    }
    let accepted = corpus.iter().filter(|c| c["ok"] == true).count();
    println!("{} cases ({} accepted by mvdan bash)", corpus.len(), accepted);
    println!("{:<14} {:>7} {:>16} {:>16} {:>10} {:>10} {:>12}", "candidate", "parsed", "rej(go accepts)", "acc(go rejects)", "lower==go", "lower!=go", "convert-err");
    for (n, tl) in names.iter().zip(&t) {
        println!("{:<14} {:>7} {:>16} {:>16} {:>10} {:>10} {:>12}", n, tl.parsed, tl.rej_go_acc, tl.acc_go_rej, tl.eq, tl.ne, tl.err_go_acc);
    }
    println!("bash converter: {stats:?}");
    std::fs::write(details, out.iter().map(|v| v.to_string()).collect::<Vec<_>>().join("\n") + "\n").unwrap();
}

fn pct(v: &mut [Duration], p: f64) -> Duration {
    v.sort();
    v[((v.len() as f64 - 1.0) * p) as usize]
}

fn bench(path: &str, nspawn: usize) {
    let corpus: Vec<String> =
        std::fs::read_to_string(path).unwrap().lines().map(|l| serde_json::from_str::<Value>(l).unwrap()["src"].as_str().unwrap().to_string()).collect();
    let env = lower::base_env();
    // brush, in process
    let mut v = vec![];
    for _ in 0..5 {
        for s in &corpus {
            let t = Instant::now();
            let _ = cand_brush::convert_src(s).map(|n| lower::lower(&n, &env));
            v.push(t.elapsed());
        }
    }
    println!("brush in-process parse+lower: p50 {:?} p99 {:?} (n={})", pct(&mut v, 0.5), pct(&mut v, 0.99), v.len());
    // bash served
    let t0 = Instant::now();
    let mut srv = bashast::Server::start().unwrap();
    let _ = srv.parse("true").unwrap();
    println!("bash server start (spawn + enable -f + first parse): {:?}", t0.elapsed());
    let mut v = vec![];
    let mut vl = vec![];
    for _ in 0..5 {
        for s in &corpus {
            let t = Instant::now();
            let raw = srv.parse(s).unwrap();
            v.push(t.elapsed());
            let cv = cand_bash::Conv::new(false);
            let _ = cv.script(&raw).map(|n| lower::lower(&n, &env));
            vl.push(t.elapsed());
        }
    }
    println!("bash served parse (round trip): p50 {:?} p99 {:?} (n={})", pct(&mut v, 0.5), pct(&mut v, 0.99), v.len());
    println!("bash served parse+convert+lower: p50 {:?} p99 {:?}", pct(&mut vl, 0.5), pct(&mut vl, 0.99));
    // bash one process per command
    let mut v = vec![];
    for s in corpus.iter().take(nspawn) {
        let t = Instant::now();
        let _ = bashast::once(s);
        v.push(t.elapsed());
    }
    println!("bash spawn-per-parse: p50 {:?} p99 {:?} (n={})", pct(&mut v, 0.5), pct(&mut v, 0.99), v.len());
}
