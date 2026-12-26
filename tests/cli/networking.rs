use crate::common::*;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, UdpSocket};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

struct ChildGuard(std::process::Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_tcp_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn wait_for_port(port: u16) {
    let addr = format!("127.0.0.1:{}", port).parse().unwrap();
    for _ in 0..200 {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(100)).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("server did not start on port {}", port);
}

fn spawn_server(mode: &str, file: &Path, exe: Option<&Path>, port: u16) -> ChildGuard {
    let child = if mode == "interp" {
        Command::new(ram())
            .arg("run")
            .arg(file)
            .arg(port.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    } else {
        Command::new(exe.unwrap())
            .arg(port.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };
    let guard = ChildGuard(child);
    wait_for_port(port);
    guard
}

fn tcp_exchange(port: u16, payload: &[u8]) -> Vec<u8> {
    let addr = format!("127.0.0.1:{}", port).parse().unwrap();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(payload).unwrap();
    // A server may close as soon as it has parsed an error request; shutdown
    // can then report NotConnected. For normal exchanges it still half-closes
    // the write side so servers waiting for EOF finish promptly.
    let _ = stream.shutdown(Shutdown::Write);
    let mut out = Vec::new();
    if let Err(e) = stream.read_to_end(&mut out) {
        assert_eq!(
            e.kind(),
            std::io::ErrorKind::ConnectionReset,
            "unexpected TCP read error: {}",
            e
        );
    }
    out
}

fn http_response(port: u16, request: &[u8]) -> String {
    String::from_utf8(tcp_exchange(port, request)).unwrap()
}

fn spawn_raw_http_server(response: &'static [u8]) -> (u16, thread::JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            match listener.accept() {
                Ok((s, _)) => break s,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline, "raw server accept timed out");
                    thread::sleep(Duration::from_millis(10));
                }
                Err(e) => panic!("raw server accept failed: {}", e),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut request = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = stream.read(&mut buf).unwrap();
            assert!(n > 0, "request ended before it was complete");
            request.extend_from_slice(&buf[..n]);
            if request.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
        }
        // Consume the Content-Length body when present.
        let head_text = String::from_utf8_lossy(&request).to_lowercase();
        if let Some(pos) = head_text.find("content-length:") {
            let rest = &head_text[pos + "content-length:".len()..];
            let end = rest.find("\r\n").unwrap_or(rest.len());
            let len: usize = rest[..end].trim().parse().unwrap_or(0);
            while request.len() < head_text.find("\r\n\r\n").unwrap() + 4 + len {
                let n = stream.read(&mut buf).unwrap();
                assert!(n > 0, "request body ended early");
                request.extend_from_slice(&buf[..n]);
            }
        }
        // Deliberately send in small pieces to exercise partial reads.
        for chunk in response.chunks(17) {
            stream.write_all(chunk).unwrap();
            stream.flush().unwrap();
            thread::sleep(Duration::from_millis(2));
        }
        stream.shutdown(Shutdown::Write).unwrap();
        request
    });
    (port, handle)
}

const WEB_SRC: &str = r#"
import "std:url" as url
import "std:http" as http

let no_headers: [(Str, Str)] = []
match url.parse("https://user@Example.COM:8443/a%20b?x=1+2&flag#frag") {
    Result.Ok(u) => {
        assert_eq(u.scheme, "https")
        assert_eq(u.userinfo, "user")
        assert_eq(u.host, "example.com")
        assert_eq(u.port, 8443)
        assert_eq(u.path, "/a%20b")
        assert_eq(u.query, "x=1+2&flag")
        assert_eq(u.fragment, "frag")
        assert_eq(url.format(u), "https://user@example.com:8443/a%20b?x=1+2&flag#frag")
        assert_eq(url.default_port("HTTP"), 80)
        assert_eq(url.default_port("https"), 443)
        assert_eq(url.default_port("ftp"), 0)
    }
    Result.Err(e) => assert_eq(e, "unexpected URL failure")
}
match url.parse("http://[::1]:8080/") {
    Result.Ok(u) => assert_eq(url.format(u), "http://[::1]:8080/")
    Result.Err(e) => assert_eq(e, "unexpected IPv6 failure")
}
match url.parse("http://example.com") {
    Result.Ok(u) => assert_eq(url.format(u), "http://example.com/")
    Result.Err(e) => assert_eq(e, "unexpected default path failure")
}
assert(match url.parse("http://example.com:0/") { Result.Err(e) => contains(e, "1..=65535"), Result.Ok(_) => false })
assert(match url.parse("http://example.com:abc/") { Result.Err(e) => contains(e, "digits"), Result.Ok(_) => false })
assert(match url.parse("http://[::1/") { Result.Err(e) => contains(e, "closing"), Result.Ok(_) => false })
assert(match url.parse("http://exa mple.com/") { Result.Err(e) => contains(e, "percent-encoded"), Result.Ok(_) => false })
assert(match url.parse("http://bücher.example/") { Result.Err(e) => contains(e, "non-ASCII"), Result.Ok(_) => false })
assert(match url.parse("example.com/x") { Result.Err(e) => contains(e, "scheme"), Result.Ok(_) => false })
assert_eq(url.percent_encode("a b/c"), "a%20b%2Fc")
assert_eq(url.percent_decode("a%20b"), Result<Str, Str>.Ok("a b"))
assert(match url.percent_decode("a%ZZ") { Result.Err(_) => true, Result.Ok(_) => false })
assert(match url.percent_decode("%FF") { Result.Err(e) => contains(e, "UTF-8"), Result.Ok(_) => false })
assert_eq(url.query_get("a=1&b=two+words&flag", "b"), Option<Str>.Some("two words"))
assert_eq(url.query_get("a=1", "missing"), Option<Str>.None)
match url.path_segments("/a//b%2Fc/") {
    Result.Ok(parts) => {
        assert_eq(len(parts), 2)
        assert_eq(parts[0], "a")
        assert_eq(parts[1], "b/c")
    }
    Result.Err(e) => assert_eq(e, "unexpected path failure")
}
assert(match url.path_segments("/bad%ZZ") { Result.Err(_) => true, Result.Ok(_) => false })
let mut params: Map<Str> = Map<Str>()
map_set(params, "q", "a&b")
map_set(params, "space", "x y")
assert_eq(url.query_string(params), "q=a%26b&space=x%20y")

let request_head = "POST /items?x=1 HTTP/1.1\r\nHost: Example.COM\r\nX-Test: a\r\nx-test: b\r\nContent-Length: 5\r\n\r\n"
match http.parse_request_head(request_head) {
    Result.Ok(r) => {
        assert_eq(r.method, "POST")
        assert_eq(r.target, "/items?x=1")
        assert_eq(r.version, "HTTP/1.1")
        assert_eq(r.body, "")
        assert_eq(http.header_get(r.headers, "host"), Option<Str>.Some("Example.COM"))
        assert_eq(len(http.header_get_all(r.headers, "X-TEST")), 2)
        assert(http.header_has(r.headers, "x-test"))
        let replaced = http.header_set(r.headers, "x-test", "c")
        assert_eq(len(http.header_get_all(replaced, "x-test")), 1)
        assert_eq(http.header_get(replaced, "X-Test"), Option<Str>.Some("c"))
    }
    Result.Err(e) => assert_eq(e, "unexpected request head failure")
}
assert(match http.parse_request_head("GET / HTTP/1.1\r\nBad Header\r\n\r\n") { Result.Err(_) => true, Result.Ok(_) => false })
assert(match http.parse_request_head("GET / HTTP/1.1\r\nX: 1\r\n") { Result.Err(_) => true, Result.Ok(_) => false })
match http.parse_response_head("HTTP/1.1 201 Created\r\nContent-Length: 2\r\n\r\n") {
    Result.Ok(r) => {
        assert_eq(r.status, 201)
        assert_eq(r.reason, "Created")
        assert_eq(r.body, "")
    }
    Result.Err(e) => assert_eq(e, "unexpected response head failure")
}
assert_eq(http.status_text(200), "OK")
assert_eq(http.status_text(204), "No Content")
assert_eq(http.status_text(404), "Not Found")
assert_eq(http.status_text(302), "Found")
assert_eq(http.status_text(599), "")
assert_eq(http.split_target("/p?x=1&y=2"), ("/p", "x=1&y=2"))
assert_eq(http.split_target("/plain"), ("/plain", ""))
match http.route_match("/users/:id/files/*", "/users/42/files/a/b.txt") {
    Option.Some(m) => {
        assert_eq(map_get(m, "id"), Option<Str>.Some("42"))
        assert_eq(map_get(m, "*"), Option<Str>.Some("a/b.txt"))
    }
    Option.None => assert_eq("route", "missing")
}
assert_eq(http.route_match("/exact", "/exact"), Option<Map<Str>>.Some(Map<Str>()))
assert_eq(http.route_match("/exact", "/exact/more"), Option<Map<Str>>.None)
assert_eq(http.route_match("/u/:id", "/u/7/extra"), Option<Map<Str>>.None)
assert_eq(http.route_match("/u/:id", "/u"), Option<Map<Str>>.None)
let redirect = http.redirect_response("/login")
let redirect_text = http.response_to_string(redirect)
assert(starts_with(redirect_text, "HTTP/1.1 302 Found\r\n"))
assert(contains(redirect_text, "Location: /login\r\n"))
assert(ends_with(redirect_text, "Content-Length: 0\r\n\r\n"))
let html = http.html_response(200, "<h1>Ram</h1>")
assert(contains(http.response_to_string(html), "Content-Type: text/html; charset=utf-8\r\n"))
let bad = http.anurodh_vishleshan("NOPE\r\n\r\n")
assert(match bad { Result.Err(_) => true, Result.Ok(_) => false })
println("web modules ok")
"#;

#[test]
fn web_stdlib_modules_match_in_both_modes() {
    let (ok, out, err) = run_src("web42_modules_i", WEB_SRC);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, "web modules ok\n");
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("web42_modules_n", WEB_SRC) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, "web modules ok\n");
    }
}

#[test]
fn web_url_http_examples_pair_in_both_modes() {
    let (s_ok, s_out, s_err) = run_file(&example("web_url_http.ram"));
    assert!(s_ok, "Sanskrit example failed: {}", s_err);
    let (e_ok, e_out, e_err) = run_file(&example("web_url_http_en.ram"));
    assert!(e_ok, "English example failed: {}", e_err);
    assert_eq!(s_out, e_out);
    assert!(s_out.contains("route = id=42, rest=a/b.txt"));
    assert!(s_out.contains("segments = 2|docs|a b"));
    if let Some((n_ok, n_out, n_err)) =
        build_and_run("web_url_http_s_n", &example("web_url_http.ram"))
    {
        assert!(n_ok, "native Sanskrit example failed: {}", n_err);
        assert_eq!(n_out, s_out);
    }
    if let Some((n_ok, n_out, n_err)) =
        build_and_run("web_url_http_e_n", &example("web_url_http_en.ram"))
    {
        assert!(n_ok, "native English example failed: {}", n_err);
        assert_eq!(n_out, e_out);
    }
}

const NET_SRC: &str = r#"
fn text_from_bytes(bytes: [Int]) -> Str {
    return match bytes_to_str(bytes) {
        Option.Some(s) => s
        Option.None => "<invalid>"
    }
}

match tcp_connect("127.0.0.1", __PORT__, 1000) {
    Result.Ok(sock) => {
        println("local_port=", match tcp_local_port(sock) { Result.Ok(p) => p > 0, Result.Err(_) => false })
        println("peer=", match tcp_peer_addr(sock) { Result.Ok(a) => a == "127.0.0.1:__PORT__", Result.Err(_) => false })
        println("local=", match tcp_local_addr(sock) { Result.Ok(a) => starts_with(a, "127.0.0.1:"), Result.Err(_) => false })
        println("write=", match tcp_write(sock, "ping\n", 1000) { Result.Ok(n) => to_str(n), Result.Err(e) => "ERR " + e })
        println("until=", match tcp_read_until(sock, "\n", 64, 1000) { Result.Ok(s) => s, Result.Err(e) => "ERR " + e })
        println("exact=", match tcp_read_exact(sock, 4, 1000) { Result.Ok(b) => text_from_bytes(b), Result.Err(e) => "ERR " + e })
        println("bytes=", match tcp_read_bytes(sock, 3, 1000) { Result.Ok(b) => bytes_to_hex(b), Result.Err(e) => "ERR " + e })
        println("eof_text=[", match tcp_read(sock, 8, 1000) { Result.Ok(s) => s, Result.Err(e) => "ERR " + e }, "]")
        println("eof_bytes=", match tcp_read_bytes(sock, 8, 1000) { Result.Ok(b) => len(b), Result.Err(_) => -1 })
        println("closed=", match tcp_close(sock) { Result.Ok(b) => b, Result.Err(_) => false })
        println("after_close=", match tcp_read(sock, 8, 100) { Result.Ok(_) => "ok", Result.Err(_) => "err" })
    }
    Result.Err(e) => println("connect=ERR ", e)
}
println("bad_timeout=", match tcp_connect("127.0.0.1", __PORT__, -2) { Result.Ok(_) => "ok", Result.Err(_) => "err" })
println("bad_port=", match tcp_connect("127.0.0.1", 0, 100) { Result.Ok(_) => "ok", Result.Err(_) => "err" })
println("bad_high_port=", match tcp_connect("127.0.0.1", 65536, 100) { Result.Ok(_) => "ok", Result.Err(_) => "err" })
println("bad_host=", match tcp_connect("", __PORT__, 100) { Result.Ok(_) => "ok", Result.Err(_) => "err" })

match tcp_listen("127.0.0.1", 0) {
    Result.Ok(listener) => {
        println("listener_port=", match tcp_local_port(listener) { Result.Ok(p) => p > 0, Result.Err(_) => false })
        println("listener_addr=", match tcp_local_addr(listener) { Result.Ok(a) => starts_with(a, "127.0.0.1:"), Result.Err(_) => false })
        match tcp_close(listener) { Result.Ok(_) => {}, Result.Err(_) => {} }
        println("listener_closed=", match tcp_local_port(listener) { Result.Ok(_) => false, Result.Err(_) => true })
    }
    Result.Err(e) => println("listen=ERR ", e)
}

match tcp_connect("127.0.0.1", __TIMEOUT_PORT__, 1000) {
    Result.Ok(sock) => {
        println("timeout_read=", match tcp_read_until(sock, "\n", 64, 100) { Result.Ok(_) => false, Result.Err(e) => contains(e, "timed out") })
        match tcp_close(sock) { Result.Ok(_) => {}, Result.Err(_) => {} }
    }
    Result.Err(e) => println("timeout_connect=ERR ", e)
}

match udp_bind("127.0.0.1", 0) {
    Result.Ok(sock) => {
        println("udp_local_port=", match tcp_local_port(sock) { Result.Ok(p) => p > 0, Result.Err(_) => false })
        println("udp_send=", match udp_send_to(sock, "127.0.0.1", __UDP_PORT__, "ping", 1000) { Result.Ok(n) => to_str(n), Result.Err(e) => "ERR " + e })
        match udp_recv_from(sock, 64, 1000) {
            Result.Ok(reply) => println("udp=", reply.0, "|", reply.1 == "127.0.0.1", "|", reply.2 == __UDP_PORT__)
            Result.Err(e) => println("udp=ERR ", e)
        }
        println("udp_timeout=", match udp_recv_from(sock, 64, 100) { Result.Ok(_) => false, Result.Err(e) => contains(e, "timed out") })
        println("udp_closed=", match udp_close(sock) { Result.Ok(b) => b, Result.Err(_) => false })
        println("udp_after_close=", match udp_send_to(sock, "127.0.0.1", __UDP_PORT__, "x", 100) { Result.Ok(_) => "ok", Result.Err(_) => "err" })
    }
    Result.Err(e) => println("udp_bind=ERR ", e)
}
println("udp_bad_port=", match udp_bind("127.0.0.1", 70000) { Result.Ok(_) => "ok", Result.Err(_) => "err" })
"#;

#[test]
fn socket_builtins_match_in_both_modes() {
    let expected = "local_port=true\npeer=true\nlocal=true\nwrite=5\nuntil=hello world\n\nexact=rest\nbytes=58595a\neof_text=[]\neof_bytes=0\nclosed=true\nafter_close=err\nbad_timeout=err\nbad_port=err\nbad_high_port=err\nbad_host=err\nlistener_port=true\nlistener_addr=true\nlistener_closed=true\ntimeout_read=true\nudp_local_port=true\nudp_send=4\nudp=pong:ping|true|true\nudp_timeout=true\nudp_closed=true\nudp_after_close=err\nudp_bad_port=err\n";

    for mode in ["interp", "native"] {
        // TCP scripted server.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let tcp = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = Vec::new();
            let mut b = [0u8; 1];
            while !line.ends_with(b"\n") {
                let n = stream.read(&mut b).unwrap();
                assert!(n > 0);
                line.push(b[0]);
            }
            assert_eq!(line, b"ping\n");
            stream.write_all(b"hello ").unwrap();
            thread::sleep(Duration::from_millis(30));
            stream.write_all(b"world\nrest").unwrap();
            thread::sleep(Duration::from_millis(30));
            stream.write_all(b"XYZ").unwrap();
            stream.flush().unwrap();
        });

        // TCP timeout server: accept and stay silent past the client's timeout.
        let timeout_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let timeout_port = timeout_listener.local_addr().unwrap().port();
        let timeout_thread = thread::spawn(move || {
            let (stream, _) = timeout_listener.accept().unwrap();
            thread::sleep(Duration::from_millis(250));
            drop(stream);
        });

        // UDP echo server with a prefix.
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        udp.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        let udp_port = udp.local_addr().unwrap().port();
        let udp_thread = thread::spawn(move || {
            let mut buf = [0u8; 2048];
            let (n, peer) = udp
                .recv_from(&mut buf)
                .expect("UDP test server timed out waiting for native/interpreter client");
            let mut reply = b"pong:".to_vec();
            reply.extend_from_slice(&buf[..n]);
            udp.send_to(&reply, peer).unwrap();
        });

        let src = NET_SRC
            .replace("__PORT__", &port.to_string())
            .replace("__TIMEOUT_PORT__", &timeout_port.to_string())
            .replace("__UDP_PORT__", &udp_port.to_string());

        if mode == "interp" {
            let (ok, out, err) = run_src("net42_i", &src);
            assert!(ok, "interpreter failed: {}", err);
            assert_eq!(out, expected);
        } else if let Some((n_ok, n_out, n_err)) = build_and_run_src("net42_n", &src) {
            assert!(n_ok, "native failed: {}", n_err);
            assert_eq!(n_out, expected);
        }
        tcp.join().unwrap();
        timeout_thread.join().unwrap();
        udp_thread.join().unwrap();
    }
}

#[test]
fn tcp_echo_examples_serve_clients_in_both_modes() {
    let payload: Vec<u8> = (0..70000u32).map(|i| b'a' + (i % 26) as u8).collect();
    for file_name in ["net_tcp_echo.ram", "net_tcp_echo_en.ram"] {
        let file = example(file_name);
        let native = build_exe(&format!("tcp_echo_{}", file_name), &file);
        for mode in ["interp", "native"] {
            if mode == "native" && native.is_none() {
                continue;
            }
            let port = free_tcp_port();
            let _server = spawn_server(mode, &file, native.as_deref(), port);
            let echoed = tcp_exchange(port, &payload);
            assert_eq!(
                echoed, payload,
                "{} {} large echo mismatch",
                file_name, mode
            );
            let second = tcp_exchange(port, b"second connection\n");
            assert_eq!(
                second, b"second connection\n",
                "{} {} second connection",
                file_name, mode
            );
        }
    }
}

fn sample_http_request() -> &'static [u8] {
    b"POST /echo HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: 8\r\n\r\n{\"a\": 1}"
}

#[test]
fn http_json_server_examples_handle_framing_in_both_modes() {
    for file_name in ["net_http_json_server.ram", "net_http_json_server_en.ram"] {
        let file = example(file_name);
        let native = build_exe(&format!("http_srv_{}", file_name), &file);
        for mode in ["interp", "native"] {
            if mode == "native" && native.is_none() {
                continue;
            }
            let port = free_tcp_port();
            let _server = spawn_server(mode, &file, native.as_deref(), port);

            let health = http_response(port, b"GET /health HTTP/1.1\r\nHost: x\r\n\r\n");
            assert!(
                health.starts_with("HTTP/1.1 200 OK\r\n"),
                "{}\n{}",
                file_name,
                health
            );
            assert!(health.ends_with("\r\n\r\nok"), "{}\n{}", file_name, health);

            let content_length = http_response(port, sample_http_request());
            assert!(
                content_length.starts_with("HTTP/1.1 200 OK\r\n"),
                "{} {}:\n{}",
                file_name,
                mode,
                content_length
            );
            assert!(
                content_length.contains("Content-Type: application/json; charset=utf-8\r\n"),
                "{}",
                content_length
            );
            assert!(
                content_length.ends_with("\r\n\r\n{\"a\":1}"),
                "{} {}:\n{}",
                file_name,
                mode,
                content_length
            );

            let chunked = b"POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n5\r\n{\"ok\"\r\n6\r\n:true}\r\n0\r\n\r\n";
            let chunked_resp = http_response(port, chunked);
            assert!(
                chunked_resp.ends_with("\r\n\r\n{\"ok\":true}"),
                "{} {} chunked:\n{}",
                file_name,
                mode,
                chunked_resp
            );

            let bad = http_response(
                port,
                b"POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 3\r\n\r\n{x}",
            );
            assert!(
                bad.starts_with("HTTP/1.1 400 Bad Request\r\n"),
                "{} {}:\n{}",
                file_name,
                mode,
                bad
            );
            assert!(bad.ends_with("\r\n\r\n{\"error\":\"invalid json\"}"));

            let missing = http_response(port, b"GET /missing HTTP/1.1\r\nHost: x\r\n\r\n");
            assert!(missing.starts_with("HTTP/1.1 404 Not Found\r\n"));
            assert!(missing.ends_with("\r\n\r\n{\"error\":\"not found\"}"));

            let conflicting = http_response(
                port,
                b"POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\nContent-Length: 2\r\n\r\n{}",
            );
            // The example server ignores malformed request errors and closes; it must not crash.
            assert!(conflicting.is_empty() || conflicting.starts_with("HTTP/1.1 "));

            // Server should still answer after malformed/aborted requests.
            let after = http_response(port, b"GET /health HTTP/1.1\r\nHost: x\r\n\r\n");
            assert!(after.starts_with("HTTP/1.1 200 OK\r\n"));
            assert!(after.ends_with("\r\n\r\nok"));
        }
    }
}

#[test]
fn http_json_client_examples_parse_all_response_framings() {
    let chunked: &'static [u8] = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n5\r\n{\"ok\"\r\n6\r\n:true}\r\n0\r\n\r\n";
    let close_delimited: &'static [u8] =
        b"HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{\"closed\":true}";
    let content_length: &'static [u8] =
        b"HTTP/1.1 200 OK\r\nContent-Length: 16\r\n\r\n{\"length\":\"yes\"}";
    let cases = [
        (
            "net_http_json_client.ram",
            "chunked",
            chunked,
            "{\"ok\":true}",
        ),
        (
            "net_http_json_client_en.ram",
            "close",
            close_delimited,
            "{\"closed\":true}",
        ),
        (
            "net_http_json_client.ram",
            "length",
            content_length,
            "{\"length\":\"yes\"}",
        ),
    ];
    for (file_name, label, response, expected_body) in cases {
        let file = example(file_name);
        let native = build_exe(&format!("http_cli_{}_{}", label, file_name), &file);
        for mode in ["interp", "native"] {
            if mode == "native" && native.is_none() {
                continue;
            }
            let (port, handle) = spawn_raw_http_server(response);
            let output = if mode == "interp" {
                Command::new(ram())
                    .arg("run")
                    .arg(&file)
                    .arg(port.to_string())
                    .output()
                    .unwrap()
            } else {
                Command::new(native.as_ref().unwrap())
                    .arg(port.to_string())
                    .output()
                    .unwrap()
            };
            let request = handle.join().unwrap();
            let req_text = String::from_utf8_lossy(&request);
            assert!(
                req_text.starts_with("POST /echo HTTP/1.1\r\n"),
                "{} {} request: {}",
                file_name,
                mode,
                req_text
            );
            assert!(req_text.contains("Content-Type: application/json\r\n"));
            assert!(req_text.contains("\r\n\r\n{\"from\":\"ram\",\"count\":3}"));
            assert!(
                output.status.success(),
                "{} {} failed: {}",
                file_name,
                mode,
                String::from_utf8_lossy(&output.stderr)
            );
            let stdout = String::from_utf8_lossy(&output.stdout);
            let expected_status = if label == "close" {
                "status = 201 Created"
            } else {
                "status = 200 OK"
            };
            assert_eq!(
                stdout,
                format!("{}\nbody = {}\n", expected_status, expected_body),
                "{} {} {}",
                file_name,
                mode,
                label
            );
        }
    }
}

#[test]
fn networking_rejects_bad_arguments_in_both_modes() {
    let src = r#"
println("bad_how=", match tcp_shutdown(999999, "sideways") { Result.Ok(_) => "ok", Result.Err(_) => "err" })
println("unknown_tcp=", match tcp_read(999999, 8, 100) { Result.Ok(_) => "ok", Result.Err(_) => "err" })
println("unknown_udp=", match udp_recv_from(999999, 8, 100) { Result.Ok(_) => "ok", Result.Err(_) => "err" })
println("bad_recv_size=", match udp_recv_from(999999, 0, 100) { Result.Ok(_) => "ok", Result.Err(_) => "err" })
println("bad_shutdown_timeout=", match tcp_shutdown(-5, "both") { Result.Ok(_) => "ok", Result.Err(_) => "err" })
println("bad_bytes=", match udp_send_to(999999, "127.0.0.1", 9, "x", -9) { Result.Ok(_) => "ok", Result.Err(_) => "err" })
println("neg_read_timeout=", match tcp_read(999999, 8, -2) { Result.Ok(_) => "ok", Result.Err(_) => "err" })
"#;
    let expected = "bad_how=err\nunknown_tcp=err\nunknown_udp=err\nbad_recv_size=err\nbad_shutdown_timeout=err\nbad_bytes=err\nneg_read_timeout=err\n";
    let (ok, out, err) = run_src("net42_bad_i", src);
    assert!(ok, "interpreter failed: {}", err);
    assert_eq!(out, expected);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("net42_bad_n", src) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, expected);
    }
}
