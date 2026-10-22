fn main() {
    let which = std::env::args().nth(1).unwrap();
    let mut src = String::new(); std::io::Read::read_to_string(&mut std::io::stdin(), &mut src).unwrap(); let src = src.trim_end_matches('\n').to_string();
    match which.as_str() {
        "brush" => {
            let opts = brush_parser::ParserOptions::default();
            let mut p = brush_parser::Parser::new(std::io::BufReader::new(src.as_bytes()), &opts);
            let prog = p.parse_program();
            println!("{prog:#?}");
            if let Ok(prog) = prog { let _ = prog; }
        }
        "brushword" => {
            let opts = brush_parser::ParserOptions::default();
            println!("{:#?}", brush_parser::word::parse(&src, &opts));
        }
        "shuck" => {
            let r = shuck_parser::parser::Parser::new(&src).parse();
            println!("{:?} {:?}\n{:#?}", r.status, r.diagnostics, r.file.body);
        }
        _ => {}
    }
}
