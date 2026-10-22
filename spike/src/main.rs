//! ltk parser spike. See justfile: `just corpus build run fuzz`, `just cmp <cmd>`.
//! Lowers the corpus with brush-parser and shuck-parser through a shared
//! transliteration of ltk's Go lowering (lower.rs) and compares against the Go
//! oracle; yash-syntax, rable and tree-sitter-bash are parse-only.
mod cand_brush;
mod cand_shuck;
mod lower;
mod neutral;

use serde_json::Value;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::str::FromStr;

#[derive(Default)]
struct Tally {
    parsed: usize,
    rejected_go_accepts: usize,
    accepted_go_rejects: usize,
    panics: usize,
    lowered_eq: usize,
    lowered_ne: usize,
}

fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|e| {
        e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
    })
}

fn parse_only(name: &str, src: &str) -> Result<(), String> {
    match name {
        "yash" => yash_syntax::syntax::List::from_str(src).map(|_| ()).map_err(|e| format!("{e}")),
        "rable" => rable::parse(src, true).map(|_| ()).map_err(|e| format!("{e}")),
        "tree-sitter-bash" => {
            let mut p = tree_sitter::Parser::new();
            p.set_language(&tree_sitter_bash::LANGUAGE.into()).unwrap();
            let t = p.parse(src, None).ok_or("no tree")?;
            if t.root_node().has_error() { Err("ERROR/MISSING node".into()) } else { Ok(()) }
        }
        _ => unreachable!(),
    }
}

fn main() {
    let quiet = std::env::var("LOUD").is_err(); if quiet { std::panic::set_hook(Box::new(|_| {})); }
    let path = std::env::args().nth(1).expect("corpus.jsonl");
    if path == "--depth" {
        // usage: --depth <cand> <shape> <n> ; runs in-process so a stack overflow aborts visibly
        let a: Vec<String> = std::env::args().collect();
        let n: usize = a[4].parse().unwrap();
        let src = match a[3].as_str() {
            "subst" => format!("{}x{}", "echo $(".repeat(n), ")".repeat(n)),
            "subshell" => format!("{}x{}", "( ".repeat(n), " )".repeat(n)),
            "brace" => format!("{}x{}", "{ ".repeat(n), "; }".repeat(n)),
            "andor" => vec!["a"; n].join(" && "),
            "pipe" => vec!["a"; n].join(" | "),
            "dquote" => format!("{}x{}", "\"$(echo ".repeat(n), ")\"".repeat(n)),
            "param" => format!("echo {}x{}", "${a:-".repeat(n), "}".repeat(n)),
            _ => panic!(),
        };
        let env = lower::base_env();
        let t = std::time::Instant::now();
        let r = guarded(|| match a[2].as_str() {
            "brush" => cand_brush::convert_src(&src).map(|n| lower::lower(&n, &env).to_json().to_string().len()),
            "shuck" => cand_shuck::convert_src(&src).map(|n| lower::lower(&n, &env).to_json().to_string().len()),
            other => parse_only(other, &src).map(|_| 0),
        });
        println!("{} {} {}: {:?} in {:?}", a[2], a[3], n, r.map(|x| x.map_err(|e| e.chars().take(80).collect::<String>())), t.elapsed());
        return;
    }
    if path == "--fuzz" {
        let corpus: Vec<Value> = std::fs::read_to_string(std::env::args().nth(2).unwrap()).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let cand = std::env::args().nth(3).unwrap();
        let iters: usize = std::env::args().nth(4).unwrap().parse().unwrap();
        let env = lower::base_env();
        let mut seed: u64 = 0x9E3779B97F4A7C15;
        let mut rnd = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        let alphabet = ["$(", ")", "`", "\"", "'", "\\", "{", "}", "(", "((", "))", "[[", "]]", "<<", "EOF\n", "\n", ";", "&", "|", "${", "<(", "$'", "=", " ", "#", "~", "!", "*", "$((", "${x:-", "<<<", ">&", "\x00", "é"];
        let mut panics = 0; let mut slow = 0;
        for _ in 0..iters {
            let base = corpus[(rnd() as usize) % corpus.len()]["src"].as_str().unwrap().to_string();
            let mut s: Vec<char> = base.chars().collect();
            for _ in 0..(1 + rnd() % 4) {
                let pos = if s.is_empty() { 0 } else { (rnd() as usize) % (s.len() + 1) };
                match rnd() % 3 {
                    0 => { let ins = alphabet[(rnd() as usize) % alphabet.len()]; for (k, c) in ins.chars().enumerate() { s.insert(pos + k, c); } }
                    1 => { if pos < s.len() { s.remove(pos); } }
                    _ => { s.truncate(pos); }
                }
            }
            let src: String = s.into_iter().collect();
            if let Ok(f) = std::env::var("EMIT") {
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new().append(true).create(true).open(f).unwrap();
                writeln!(f, "{}", serde_json::json!(src)).unwrap();
            }
            let t = std::time::Instant::now();
            let r = guarded(|| match cand.as_str() {
                "brush" => cand_brush::convert_src(&src).map(|n| lower::lower(&n, &env).to_json().to_string().len()),
                "shuck" => cand_shuck::convert_src(&src).map(|n| lower::lower(&n, &env).to_json().to_string().len()),
                other => parse_only(other, &src).map(|_| 0),
            });
            if t.elapsed().as_millis() > 200 { slow += 1; println!("SLOW {:?} {:?}", t.elapsed(), src); }
            if let Err(p) = r { panics += 1; if panics <= 8 { println!("PANIC {:?}: {}", src, p.lines().next().unwrap_or("")); } }
        }
        println!("{cand}: {iters} mutants, {panics} panics, {slow} slow(>200ms)");
        return;
    }
    if path == "--accept" {
        let cand = std::env::args().nth(3).unwrap();
        for l in std::fs::read_to_string(std::env::args().nth(2).unwrap()).unwrap().lines() {
            let src: String = serde_json::from_str(l).unwrap();
            let r = guarded(|| match cand.as_str() {
                "brush" => cand_brush::parse(&src).map(|_| ()),
                "shuck" => cand_shuck::convert_src(&src).map(|_| ()),
                other => parse_only(other, &src),
            });
            println!("{}", match r { Ok(Ok(())) => "true", Ok(Err(_)) => "false", Err(_) => "panic" });
        }
        return;
    }
    if path == "--yash" {
        let mut src = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut src).unwrap();
        println!("{:?}", yash_syntax::syntax::List::from_str(&src).map(|l| l.to_string()));
        return;
    }
    if path == "--one" {
        let mut src = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut src).unwrap();
        let env = lower::base_env();
        for (n, r) in [
            ("brush", guarded(|| cand_brush::convert_src(&src).map(|n| lower::lower(&n, &env).to_json()))),
            ("shuck", guarded(|| cand_shuck::convert_src(&src).map(|n| lower::lower(&n, &env).to_json()))),
        ] {
            match r {
                Ok(Ok(v)) => println!("{n}: {v}"),
                Ok(Err(e)) => println!("{n}: ERR {e}"),
                Err(p) => println!("{n}: PANIC {p}"),
            }
        }
        return;
    }
    let detail = std::env::args().nth(2);
    let corpus: Vec<Value> = std::fs::read_to_string(&path).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let env = lower::base_env();
    let names = ["brush-parser", "shuck-parser", "yash", "rable", "tree-sitter-bash"];
    let mut tallies: Vec<Tally> = names.iter().map(|_| Tally::default()).collect();
    let mut details = vec![];
    for case in &corpus {
        let src = case["src"].as_str().unwrap();
        let go_ok = case["ok"].as_bool().unwrap();
        for (i, name) in names.iter().enumerate() {
            let t = &mut tallies[i];
            let res: Result<Result<Option<Value>, String>, String> = guarded(|| match *name {
                "brush-parser" => cand_brush::convert_src(src).map(|n| Some(lower::lower(&n, &env).to_json())),
                "shuck-parser" => cand_shuck::convert_src(src).map(|n| Some(lower::lower(&n, &env).to_json())),
                other => parse_only(other, src).map(|_| None),
            });
            let (ok, ir, err) = match res {
                Err(p) => {
                    t.panics += 1;
                    (false, None, format!("PANIC {p}"))
                }
                Ok(Err(e)) => (false, None, e),
                Ok(Ok(ir)) => (true, ir, String::new()),
            };
            if ok {
                t.parsed += 1;
            }
            if go_ok && !ok {
                t.rejected_go_accepts += 1;
            }
            if !go_ok && ok {
                t.accepted_go_rejects += 1;
            }
            let mut eq = None;
            if let (true, Some(ir)) = (go_ok, ir.as_ref()) {
                let e = *ir == case["ir"];
                eq = Some(e);
                if e { t.lowered_eq += 1 } else { t.lowered_ne += 1 }
            }
            details.push(serde_json::json!({"cand": name, "src": src, "go_ok": go_ok, "ok": ok, "err": err, "eq": eq, "ir": ir, "want": case["ir"], "from": case["from"]}));
        }
    }
    println!("{} cases ({} accepted by mvdan bash)", corpus.len(), corpus.iter().filter(|c| c["ok"] == true).count());
    println!("{:<18} {:>7} {:>16} {:>16} {:>7} {:>10} {:>10}", "candidate", "parsed", "rej(go accepts)", "acc(go rejects)", "panics", "lower==go", "lower!=go");
    for (n, t) in names.iter().zip(&tallies) {
        println!("{:<18} {:>7} {:>16} {:>16} {:>7} {:>10} {:>10}", n, t.parsed, t.rejected_go_accepts, t.accepted_go_rejects, t.panics, t.lowered_eq, t.lowered_ne);
    }
    if let Some(d) = detail {
        std::fs::write(d, details.iter().map(|v| v.to_string()).collect::<Vec<_>>().join("\n")).unwrap();
    }
}
