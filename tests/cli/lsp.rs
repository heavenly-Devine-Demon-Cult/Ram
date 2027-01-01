use crate::common::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout};

struct LspClient {
    child: Child,
    stdin: Option<ChildStdin>,
    reader: BufReader<ChildStdout>,
}

impl LspClient {
    fn start() -> Self {
        let mut child = Command::new(ram())
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        LspClient {
            child,
            stdin: Some(stdin),
            reader: BufReader::new(stdout),
        }
    }

    fn send_raw(&mut self, body: &str) {
        let stdin = self.stdin.as_mut().unwrap();
        write!(
            stdin,
            "Content-Length: {}\r\n\r\n{}",
            body.as_bytes().len(),
            body
        )
        .unwrap();
        stdin.flush().unwrap();
    }

    fn recv(&mut self) -> String {
        let mut len: Option<usize> = None;
        loop {
            let mut line = String::new();
            let n = self.reader.read_line(&mut line).unwrap();
            assert!(n > 0, "unexpected EOF from ram lsp");
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if trimmed.is_empty() {
                if len.is_some() {
                    break;
                }
                continue;
            }
            if let Some((name, value)) = trimmed.split_once(':') {
                if name.eq_ignore_ascii_case("Content-Length") {
                    len = Some(value.trim().parse().unwrap());
                }
            }
        }
        let len = len.expect("missing Content-Length");
        let mut buf = vec![0u8; len];
        self.reader.read_exact(&mut buf).unwrap();
        String::from_utf8(buf).unwrap()
    }

    fn initialize(&mut self, root: Option<&Path>) {
        let root_uri = match root {
            Some(p) => jstr(&format!("file://{}", p.to_string_lossy())),
            None => "null".to_string(),
        };
        self.send_raw(&format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"rootUri":{}}}}}"#,
            root_uri
        ));
        let init = self.recv();
        assert!(init.contains(r#""id":1"#), "initialize response: {}", init);
        assert!(
            init.contains(r#""documentFormattingProvider":true"#),
            "initialize response: {}",
            init
        );
        assert!(
            init.contains(r#""hoverProvider":true"#),
            "initialize response: {}",
            init
        );
        assert!(
            init.contains(r#""definitionProvider":true"#),
            "initialize response: {}",
            init
        );
        assert!(
            init.contains(r#""documentSymbolProvider":true"#),
            "initialize response: {}",
            init
        );
        assert!(
            init.contains(r#""referencesProvider":true"#),
            "initialize response: {}",
            init
        );
        assert!(
            init.contains(r#""completionProvider""#),
            "initialize response: {}",
            init
        );
        assert!(
            init.contains(r#""textDocumentSync""#),
            "initialize response: {}",
            init
        );
        self.send_raw(r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#);
    }

    fn shutdown(mut self) {
        self.send_raw(r#"{"jsonrpc":"2.0","id":99,"method":"shutdown","params":null}"#);
        let resp = self.recv();
        assert!(resp.contains(r#""id":99"#), "shutdown response: {}", resp);
        assert!(
            resp.contains(r#""result":null"#),
            "shutdown response: {}",
            resp
        );
        self.send_raw(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#);
        drop(self.stdin.take());
        let status = self.child.wait().unwrap();
        let mut err = String::new();
        if let Some(mut stderr) = self.child.stderr.take() {
            let _ = stderr.read_to_string(&mut err);
        }
        assert!(
            status.success(),
            "ram lsp exited with {:?}: {}",
            status,
            err
        );
    }
}

fn jstr(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn did_open(uri: &str, version: i64, text: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":{},"languageId":"ram","version":{},"text":{}}}}}}}"#,
        jstr(uri),
        version,
        jstr(text)
    )
}

fn did_change(uri: &str, version: i64, text: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":{},"version":{}}},"contentChanges":[{{"text":{}}}]}}}}"#,
        jstr(uri),
        version,
        jstr(text)
    )
}

#[test]
fn lsp_syncs_diagnostics_formats_and_completes() {
    let dir = workdir("lsp_basic");
    let file = dir.join("new_file.ram");
    let uri = format!("file://{}", file.to_string_lossy());
    let mut client = LspClient::start();
    client.initialize(None);

    client.send_raw(&did_open(&uri, 1, "fn main( {\n"));
    let diag = client.recv();
    assert!(diag.contains("textDocument/publishDiagnostics"), "{}", diag);
    assert!(diag.contains(r#""severity":1"#), "{}", diag);
    assert!(diag.contains(r#""code":"RAM""#), "{}", diag);
    assert!(diag.contains(r#""version":1"#), "{}", diag);

    client.send_raw(&did_change(&uri, 2, "let unused = 1\nlikh_pankti(0)\n"));
    let diag = client.recv();
    assert!(diag.contains(r#""code":"W001""#), "{}", diag);
    assert!(diag.contains(r#""severity":2"#), "{}", diag);
    assert!(diag.contains("binding `unused` is never used"), "{}", diag);
    assert!(diag.contains(r#""version":2"#), "{}", diag);

    client.send_raw(&did_change(&uri, 3, "let x = 1\nlikh_pankti(x)\n"));
    let diag = client.recv();
    assert!(diag.contains(r#""diagnostics":[]"#), "{}", diag);
    assert!(diag.contains(r#""version":3"#), "{}", diag);

    client.send_raw(&did_change(
        &uri,
        4,
        "fn  add(a:Int,b :Int)->Int{return a+b}\n",
    ));
    let _diag = client.recv();
    client.send_raw(&format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/formatting","params":{{"textDocument":{{"uri":{}}},"options":{{"tabSize":4,"insertSpaces":true}}}}}}"#,
        jstr(&uri)
    ));
    let formatted = client.recv();
    assert!(formatted.contains(r#""id":2"#), "{}", formatted);
    assert!(
        formatted.contains(r#""newText":"fn add(a: Int, b: Int) -> Int { return a + b }\n""#),
        "{}",
        formatted
    );

    client.send_raw(&did_change(&uri, 5, "kri"));
    let _diag = client.recv();
    client.send_raw(&format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"textDocument/completion","params":{{"textDocument":{{"uri":{}}},"position":{{"line":0,"character":3}}}}}}"#,
        jstr(&uri)
    ));
    let completion = client.recv();
    assert!(completion.contains(r#""id":3"#), "{}", completion);
    assert!(completion.contains(r#""label":"kriya""#), "{}", completion);
    assert!(completion.contains(r#""label":"kriyā""#), "{}", completion);
    assert!(
        completion.contains(r#""detail":"RAM keyword""#),
        "{}",
        completion
    );

    client.send_raw(r#"{"jsonrpc":"2.0","id":4,"method":"workspace/unknown","params":{}}"#);
    let err = client.recv();
    assert!(err.contains(r#""id":4"#), "{}", err);
    assert!(err.contains(r#""code":-32601"#), "{}", err);

    client.send_raw(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didClose","params":{{"textDocument":{{"uri":{}}}}}}}"#,
        jstr(&uri)
    ));
    let closed = client.recv();
    assert!(closed.contains(r#""diagnostics":[]"#), "{}", closed);
    client.shutdown();
}

#[test]
fn lsp_validates_unsaved_buffers_with_project_imports() {
    let dir = workdir("lsp_project");
    fs::write(
        dir.join("ram.toml"),
        "[package]\nname = \"lspapp\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("src/lib.ram"),
        "pub fn value() -> Int { return 7 }\n",
    )
    .unwrap();
    let main = dir.join("src/main.ram");
    fs::write(&main, "likh_pankti(0)\n").unwrap();
    let uri = format!("file://{}", main.to_string_lossy());
    let mut client = LspClient::start();
    client.initialize(Some(&dir));

    client.send_raw(&did_open(
        &uri,
        1,
        "import \"lib.ram\" as lib\nlikh_pankti(lib.value())\n",
    ));
    let diag = client.recv();
    assert!(diag.contains(r#""diagnostics":[]"#), "{}", diag);

    client.send_raw(&did_change(
        &uri,
        2,
        "import \"lib.ram\" as lib\nlikh_pankti(lib.missing())\n",
    ));
    let diag = client.recv();
    assert!(diag.contains(r#""severity":1"#), "{}", diag);
    assert!(diag.contains(r#""code":"RAM""#), "{}", diag);
    assert!(diag.contains(r#""line":"#), "{}", diag);
    client.shutdown();
}

#[test]
fn lsp_rejects_extra_arguments() {
    let out = Command::new(ram())
        .arg("lsp")
        .arg("extra")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage: ram lsp"));
}

#[test]
fn lsp_hover_and_definition_resolve_symbols() {
    let mut client = LspClient::start();
    client.initialize(None);
    let uri = "file:///tmp/hover_def.ram";
    let src = "\
// Doubles an integer.
kriya dviguna(n: purnanka) -> purnanka {
    phala n * 2
}
likh_pankti(dviguna(21))
";
    client.send_raw(&did_open(uri, 1, src));
    let _diag = client.recv();

    // Hover on call to `dviguna` (line 4, character 14)
    client.send_raw(&format!(
        r#"{{"jsonrpc":"2.0","id":20,"method":"textDocument/hover","params":{{"textDocument":{{"uri":{}}},"position":{{"line":4,"character":14}}}}}}"#,
        jstr(uri)
    ));
    let hover = client.recv();
    assert!(hover.contains(r#""id":20"#), "hover: {hover}");
    assert!(hover.contains("dviguna"), "hover: {hover}");
    assert!(hover.contains("Doubles an integer."), "hover: {hover}");

    // Go-to-definition on call to `dviguna` -> line 1, character 6..13
    client.send_raw(&format!(
        r#"{{"jsonrpc":"2.0","id":21,"method":"textDocument/definition","params":{{"textDocument":{{"uri":{}}},"position":{{"line":4,"character":14}}}}}}"#,
        jstr(uri)
    ));
    let def = client.recv();
    assert!(def.contains(r#""id":21"#), "def: {def}");
    assert!(def.contains(r#""line":1"#), "def: {def}");
    assert!(def.contains(r#""character":6"#), "def: {def}");

    // Hover on keyword `kriya` (line 1, character 2)
    client.send_raw(&format!(
        r#"{{"jsonrpc":"2.0","id":22,"method":"textDocument/hover","params":{{"textDocument":{{"uri":{}}},"position":{{"line":1,"character":2}}}}}}"#,
        jstr(uri)
    ));
    let kw_hover = client.recv();
    assert!(kw_hover.contains(r#""id":22"#), "kw_hover: {kw_hover}");
    assert!(kw_hover.contains("keyword"), "kw_hover: {kw_hover}");
    assert!(kw_hover.contains("fn"), "kw_hover: {kw_hover}");

    client.shutdown();
}

#[test]
fn lsp_document_symbols_and_references() {
    let mut client = LspClient::start();
    client.initialize(None);
    let uri = "file:///tmp/sym_refs.ram";
    let src = "\
struct Point { x: Int, y: Int }
fn helper(v: Int) -> Int {
    // helper in comment must be ignored
    let s = \"helper in string must be ignored\"
    return v + 1
}
let a = helper(1)
let b = helper(a)
";
    client.send_raw(&did_open(uri, 1, src));
    let _diag = client.recv();

    client.send_raw(&format!(
        r#"{{"jsonrpc":"2.0","id":30,"method":"textDocument/documentSymbol","params":{{"textDocument":{{"uri":{}}}}}}}"#,
        jstr(uri)
    ));
    let syms = client.recv();
    assert!(syms.contains(r#""id":30"#), "syms: {syms}");
    assert!(syms.contains(r#""name":"Point""#), "syms: {syms}");
    assert!(syms.contains(r#""name":"helper""#), "syms: {syms}");
    assert!(syms.contains(r#""name":"a""#), "syms: {syms}");

    // Find references excluding declaration on `helper` (line 6, char 10)
    client.send_raw(&format!(
        r#"{{"jsonrpc":"2.0","id":31,"method":"textDocument/references","params":{{"textDocument":{{"uri":{}}},"position":{{"line":6,"character":10}},"context":{{"includeDeclaration":false}}}}}}"#,
        jstr(uri)
    ));
    let refs = client.recv();
    assert!(refs.contains(r#""id":31"#), "refs: {refs}");
    assert_eq!(refs.matches(r#""uri":"#).count(), 2, "refs: {refs}");

    // Find references including declaration -> 3 occurrences (decl + 2 calls)
    client.send_raw(&format!(
        r#"{{"jsonrpc":"2.0","id":32,"method":"textDocument/references","params":{{"textDocument":{{"uri":{}}},"position":{{"line":6,"character":10}},"context":{{"includeDeclaration":true}}}}}}"#,
        jstr(uri)
    ));
    let refs_all = client.recv();
    assert!(refs_all.contains(r#""id":32"#), "refs_all: {refs_all}");
    assert_eq!(refs_all.matches(r#""uri":"#).count(), 3, "refs_all: {refs_all}");

    client.shutdown();
}


