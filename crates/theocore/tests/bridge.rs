#![cfg(feature = "bridge")]
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
struct Work {
    path: PathBuf,
    grid: bool,
}
impl Drop for Work {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.path).unwrap()
    }
}
struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Work {
    fn new(grid: bool) -> Self {
        let path = std::env::temp_dir().join(format!(
            "窓口 試験 {} {}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self { path, grid }
    }
    fn cmd(&self, op: &str) -> Command {
        // cargoの版で試験の置き場所の深さが違うので、上へたどって探す。
        let name = format!("examples/bridge_mock{}", std::env::consts::EXE_SUFFIX);
        let exe = std::env::current_exe()
            .unwrap()
            .ancestors()
            .map(|dir| dir.join(&name))
            .find(|path| path.is_file())
            .unwrap();
        let mut c = Command::new(exe);
        if self.grid {
            c.arg("--grid");
        }
        c.arg(op);
        if op != "serve" {
            c.arg("--work");
        }
        c.arg(&self.path);
        c
    }
    fn call(&self, op: &str, input: &Value, code: i32) -> Value {
        let o = self
            .cmd(op)
            .args(["--json", &input.to_string()])
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(code), "{o:?}");
        serde_json::from_slice(&o.stdout).unwrap()
    }
    fn change(&self) -> Value {
        json!({"base":"0","request":"一","input":{"value":if self.grid{json!(3)}else{json!("雪")}}})
    }
    fn status(&self) -> Value {
        let o = self
            .cmd("status")
            .args(["--request", "一"])
            .output()
            .unwrap();
        serde_json::from_slice(&o.stdout).unwrap()
    }
    fn server(&self, flags: &[&str]) -> Server {
        let mut s = Server(
            self.cmd("serve")
                .args(flags)
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut line = String::new();
        BufReader::new(s.0.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        assert_eq!(line.trim(), "ready");
        s
    }
}
#[test]
fn transaction() {
    for grid in [false, true] {
        let w = Work::new(grid);
        let mut c = w.change();
        let batch = json!({"base":"0","request":"一","calls":[{"name":"edit","input":c["input"]},{"name":"edit","input":{}}]});
        assert_eq!(w.call("batch", &batch, 2)["error"]["index"], 2);
        assert_eq!(w.status()["status"], "unknown");
        let result = w.call("edit", &c, 0);
        assert_eq!(result["base"], "1");
        assert_eq!(w.call("edit", &c, 0), result);
        assert_eq!(w.status()["result"], result);
        c["mode"] = json!("auto");
        assert_eq!(w.call("edit", &c, 5)["error"]["kind"], "reused");
        c["request"] = json!("二");
        assert_eq!(w.call("edit", &c, 4)["error"]["current"], "1");
        c["base"] = json!("1");
        c["mode"] = json!("alternative");
        w.call("edit", &c, 9);
        c["mode"] = json!("auto");
        let server = w.server(&["--diff"]);
        assert_eq!(w.call("edit", &c, 0)["mode"], "diff");
        assert_eq!(w.call("read_word", &json!({}), 0)["pid"], server.0.id());
        let other = Work::new(grid);
        assert_eq!(other.call("read_word", &json!({}), 0)["base"], "0");
        drop(server);
        assert_eq!(w.call("read_word", &json!({}), 0)["base"], "1");
    }
}
#[test]
fn crash() {
    for grid in [false, true] {
        for (flag, code, status) in [("--before", 81, "unknown"), ("--after", 82, "applied")] {
            let w = Work::new(grid);
            let mut s = w.server(&[flag]);
            let o = w
                .cmd("edit")
                .args(["--json", &w.change().to_string()])
                .output()
                .unwrap();
            assert!(!o.status.success());
            assert_eq!(s.0.wait().unwrap().code(), Some(code));
            assert_eq!(w.status()["status"], status);
            assert_eq!(w.call("edit", &w.change(), 0)["base"], "1");
        }
    }
}
#[test]
fn concurrent() {
    for grid in [false, true] {
        let w = Work::new(grid);
        let mut child = w
            .cmd("edit")
            .args(["--slow", "--json", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        write!(child.stdin.take().unwrap(), "{}", w.change()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(160));
        assert_eq!(w.status()["status"], "running");
        let second = w.call("edit", &w.change(), 0);
        let o = child.wait_with_output().unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&o.stdout).unwrap(), second);
        assert_eq!(second["base"], "1");
    }
}
fn exchange(w: &Work, lines: Vec<Value>) -> Vec<Value> {
    let mut child = w
        .cmd("mcp")
        .arg("--slow")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let count = if lines[0]["method"] == "initialize" {
        4
    } else {
        lines.len()
    };
    let mut stdin = child.stdin.take().unwrap();
    for v in lines {
        writeln!(stdin, "{v}").unwrap()
    }
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut responses = Vec::new();
    for _ in 0..count {
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        responses.push(serde_json::from_str(&line).unwrap());
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
    assert!(out.lines().next().is_none());
    responses
}
#[test]
fn protocols() {
    for grid in [false, true] {
        let w = Work::new(grid);
        let mut lines = vec![
            json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{"experimental":{"codex/auth-change":{}},"elicitation":{"form":{},"url":{}}},"clientInfo":{"name":"codex-mcp-client","title":"Codex","version":"0.170.0"}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{"progressToken":0}}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"_meta":{"progressToken":1},"name":"read_word","arguments":{}}}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"edit","arguments":w.change()}}),
            json!({"jsonrpc":"2.0","id":4,"method":"ping"}),
            json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":4}}),
        ];
        let old = exchange(&w, std::mem::take(&mut lines));
        assert_eq!(old.len(), 4, "{old:?}");
        assert_eq!(old[0]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(old[1]["result"]["tools"][0]["name"], "edit");
        assert_eq!(old[2]["result"]["structuredContent"]["base"], "0");
        assert_eq!(old[3]["result"]["isError"], false);
        let meta = json!({"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}});
        for (id, method) in [
            "server/discover",
            "tools/list",
            "tools/call",
            "ping",
            "ping",
        ]
        .iter()
        .enumerate()
        {
            lines.push(json!({"jsonrpc":"2.0","id":id,"method":method,"params":{"_meta":meta}}));
        }
        lines[2]["params"]["name"] = json!("read_word");
        lines[3]["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"] = json!("other");
        lines[4]["params"] = json!({});
        let new = exchange(&w, lines);
        for v in &new[..3] {
            assert_eq!(v["result"]["resultType"], "complete")
        }
        assert_eq!(new[2]["result"]["structuredContent"]["base"], "1");
        assert_eq!(new[3]["error"]["code"], -32022);
        assert_eq!(new[4]["error"]["code"], -32602);
    }
}
