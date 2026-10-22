//! Talks to ltk_ast.so. The command text only ever travels as bytes on a
//! pipe: the bash command line is fixed text, the .so path is "$1".
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

pub fn so_path() -> String {
    std::env::var("LTK_AST_SO").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../bash-builtin/ltk_ast.so").into())
}

/// extglob: mvdan's LangBash always accepts @(..) and friends.
const WRAP: &str = r#"enable -f "$1" ltk_ast || exit 3; shopt -s extglob; ltk_ast "${@:2}""#;

fn command(extra: &[&str]) -> Command {
    let mut c = Command::new("/bin/bash");
    c.args(["--norc", "--noprofile", "-c", WRAP, "ltk_ast"]).arg(so_path()).args(extra);
    // A clean environment: no BASH_ENV/ENV startup file, no exported functions.
    c.env_clear().env("PATH", "/usr/bin:/bin").env("LC_ALL", "C.UTF-8");
    c
}

pub fn parse_json(v: &[u8]) -> Result<Value, String> {
    let mut de = serde_json::Deserializer::from_slice(v);
    de.disable_recursion_limit();
    serde::Deserialize::deserialize(&mut de).map_err(|e| format!("bad json from ltk_ast: {e}"))
}

/// One bash process per parse.
pub fn once(src: &str) -> Result<Value, String> {
    let mut ch = command(&[]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    ch.stdin.take().unwrap().write_all(src.as_bytes()).map_err(|e| e.to_string())?;
    let out = ch.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(format!("ltk_ast exited {:?}: {}", out.status, String::from_utf8_lossy(&out.stderr)));
    }
    parse_json(&out.stdout)
}

/// A persistent `ltk_ast -s` co-process speaking "<len>\n<bytes>" frames.
pub struct Server {
    child: Child,
    tx: ChildStdin,
    rx: BufReader<ChildStdout>,
}

impl Server {
    pub fn start() -> Result<Server, String> {
        let mut child = command(&["-s"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
        let tx = child.stdin.take().unwrap();
        let rx = BufReader::new(child.stdout.take().unwrap());
        Ok(Server { child, tx, rx })
    }

    pub fn parse(&mut self, src: &str) -> Result<Value, String> {
        write!(self.tx, "{}\n", src.len()).and_then(|_| self.tx.write_all(src.as_bytes())).and_then(|_| self.tx.flush()).map_err(|e| e.to_string())?;
        let mut line = Vec::new();
        self.rx.read_until(b'\n', &mut line).map_err(|e| e.to_string())?;
        if line.is_empty() {
            return Err(format!("ltk_ast server died: {:?}", self.child.try_wait()));
        }
        parse_json(&line)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
