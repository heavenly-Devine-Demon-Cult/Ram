use crate::common::*;

fn run_with_headless(file: &Path) -> (bool, String, String) {
    let out = Command::new(ram())
        .arg("run")
        .arg(file)
        .env("RAM_GUI_HEADLESS", "1")
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n"),
    )
}

fn build_and_run_headless(name: &str, file: &Path) -> Option<(bool, String, String)> {
    if find_cc().is_none() {
        eprintln!(
            "note: skipping native GUI test `{}` (no C compiler found)",
            name
        );
        return None;
    }
    let dir = workdir(&format!("gui_native_{}", name));
    let exe = dir.join("prog");
    let build = Command::new(ram())
        .arg("build")
        .arg(file)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "ram build failed for {}:\nstdout: {}\nstderr: {}",
        name,
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let mut actual = exe.clone();
    if !actual.exists() {
        let with_ext = exe.with_extension("exe");
        if with_ext.exists() {
            actual = with_ext;
        }
    }
    let out = Command::new(&actual)
        .env("RAM_GUI_HEADLESS", "1")
        .output()
        .unwrap();
    Some((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n"),
    ))
}

const RENDER_OUT: &str =
    "canvas=120x48\ntext_size=55x9\npixels=303572735,782260991,4038994175\nchecksum=3046856126\n";
const RENDER_OUT_SANSKRIT: &str = "phalak=120x48\nlekha_maap=55x9\nbindu=303572735,782260991,4038994175\nchitra_anksha=3046856126\n";

#[test]
fn gui_renderer_snapshot_is_deterministic_and_matches_native() {
    let sanskrit = example("gui_render.ram");
    let english = example("gui_render_en.ram");
    let (ok, out, err) = run_file(&sanskrit);
    assert!(ok, "interpreter failed: {err}");
    assert_eq!(out, RENDER_OUT_SANSKRIT);
    let (ok, out, err) = run_file(&english);
    assert!(ok, "interpreter English failed: {err}");
    assert_eq!(out, RENDER_OUT);

    if let Some((ok, native, err)) = build_and_run_headless("render", &english) {
        assert!(ok, "native renderer failed: {err}");
        assert_eq!(native, RENDER_OUT);
    }
}

#[test]
fn gui_alpha_blending_uses_straight_alpha() {
    let (ok, out, err) = run_src(
        "gui_alpha_blend",
        r#"agama "std:gui" as gui
let c = match gui.canvas_new(4, 2) {
    Result.Ok(c) => c,
    Result.Err(e) => gui.Canvas { width: 1, height: 1, pixels: [0] }
}
gui.canvas_fill_rect(c, 0, 0, 2, 2, gui.rgba(200, 100, 50, 128))
println("on_clear=", gui.canvas_get(c, 0, 0))
gui.canvas_clear(c, gui.rgb(18, 24, 38))
gui.canvas_fill_rect(c, 0, 0, 2, 2, gui.rgba(255, 80, 80, 128))
println("on_opaque=", gui.canvas_get(c, 0, 0))
gui.canvas_clear(c, gui.rgba(10, 20, 30, 0))
println("clear_alpha=", gui.canvas_get(c, 1, 1))
"#,
    );
    assert!(ok, "alpha test failed: {err}");
    assert_eq!(
        out,
        "on_clear=3362009728\non_opaque=2301901823\nclear_alpha=169090560\n"
    );
}

#[test]
fn gui_headless_window_events_and_errors_work_in_both_backends() {
    if find_cc().is_none() {
        eprintln!("note: skipping native headless window test (no C compiler found)");
    }
    let dir = workdir("gui_events_src");
    let file = dir.join("main.ram");
    fs::write(
        &file,
        r#"agama "std:gui" as gui

println("platform=", gui.platform())
let window = match gui.window_new("ram", 64, 32) {
    Result.Ok(w) => w,
    Result.Err(e) => {
        println("window_err=", e)
        gui.Window { id: 0 }
    }
}
println("size=", gui.window_size(window))
println("scale=", gui.window_scale(window))
let canvas = match gui.canvas_new(64, 32) {
    Result.Ok(c) => c,
    Result.Err(e) => gui.Canvas { width: 1, height: 1, pixels: [0] }
}
gui.canvas_clear(canvas, gui.rgb(1, 2, 3))
match gui.window_present(window, canvas) {
    Result.Ok(ok) => println("present=", ok),
    Result.Err(e) => println("present_err=", e)
}
let small = match gui.canvas_new(2, 2) {
    Result.Ok(c) => c,
    Result.Err(e) => gui.Canvas { width: 1, height: 1, pixels: [0] }
}
match gui.window_present(window, small) {
    Result.Ok(ok) => println("small=", ok),
    Result.Err(e) => println("small_err=", e)
}
match gui.window_resize(window, 80, 40) {
    Result.Ok(ok) => println("resize_ok=", ok),
    Result.Err(e) => println("resize_err=", e)
}
match gui.window_poll(window, 0) {
    gui.Event.Resize(w, h) => println("event_resize=", w, "x", h),
    _ => println("event_other")
}
println("size2=", gui.window_size(window))
println("bad_inject=", gui.window_inject_event(window, 99, 0, 0, 0, 0))
println("inject_p=", gui.window_inject_event(window, 4, 10, 12, 1, 1))
match gui.window_poll(window, 0) {
    gui.Event.PointerDown(x, y, b, d) => println("pointer_down=", x, ",", y, ",", b, ",", d),
    _ => println("event_other")
}
println("inject_t=", gui.window_inject_event(window, 10, 65, 0, 0, 0))
match gui.window_poll(window, 0) {
    gui.Event.Text(s) => println("text=", s),
    _ => println("event_other")
}
println("inject_k=", gui.window_inject_event(window, 8, 2, 1, 0, 0))
match gui.window_poll(window, 0) {
    gui.Event.KeyDown(code, mods, rep) => println("key_down=", code, ",", mods, ",", rep),
    _ => println("event_other")
}
println("inject_w=", gui.window_inject_event(window, 7, 5, 6, 0, 0 - 1))
match gui.window_poll(window, 0) {
    gui.Event.Wheel(x, y, dx, dy) => println("wheel=", x, ",", y, ",", dx, ",", dy),
    _ => println("event_other")
}
println("inject_close=", gui.window_inject_event(window, 1, 0, 0, 0, 0))
match gui.window_poll(window, 0) {
    gui.Event.Close => println("closed_event"),
    _ => println("event_other")
}
match gui.window_poll(window, 0) {
    gui.Event.Timeout => println("timeout"),
    _ => println("event_other")
}
println("clip=", gui.window_clipboard_set(window, "नमस्ते"), " ", gui.window_clipboard_get(window))
println("redraw=", gui.window_request_redraw(window))
match gui.window_poll(window, 0) {
    gui.Event.Redraw => println("redraw_event"),
    _ => println("event_other")
}
println("title=", gui.window_set_title(window, "नया"))
gui.window_destroy(window)
println("destroyed_size=", gui.window_size(window))
let my_window = gui.window_new("bad", 0, 10)
match my_window {
    Result.Ok(w) => println("bad_ok"),
    Result.Err(e) => println("bad_window_err=", e)
}
"#,
    )
    .unwrap();

    let (ok, out, err) = run_with_headless(&file);
    assert!(ok, "interpreter GUI events failed: {err}");
    let expected = concat!(
        "platform=headless\n",
        "size=(64, 32)\n",
        "scale=1\n",
        "present=true\n",
        "small_err=expected 2048 pixels for 64x32, got 4\n",
        "resize_ok=true\n",
        "event_resize=80x40\n",
        "size2=(80, 40)\n",
        "bad_inject=false\n",
        "inject_p=true\n",
        "pointer_down=10,12,1,1\n",
        "inject_t=true\n",
        "text=A\n",
        "inject_k=true\n",
        "key_down=2,1,0\n",
        "inject_w=true\n",
        "wheel=5,6,0,-1\n",
        "inject_close=true\n",
        "closed_event\n",
        "timeout\n",
        "clip=true नमस्ते\n",
        "redraw=true\n",
        "redraw_event\n",
        "title=true\n",
        "destroyed_size=(0, 0)\n",
        "bad_window_err=window width and height must be in 1..=8192\n",
    );
    assert_eq!(out, expected);

    if let Some((ok, native, err)) = build_and_run_headless("events", &file) {
        assert!(ok, "native GUI events failed: {err}");
        assert_eq!(native, expected, "interpreter/native GUI event mismatch");
    }
}

#[test]
fn gui_emit_c_contains_backends_for_all_targets() {
    let file = example("gui_render.ram");
    let linux = Command::new(ram())
        .args(["emit-c", "--target", "x86_64-unknown-linux-gnu"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(
        linux.status.success(),
        "{}",
        String::from_utf8_lossy(&linux.stderr)
    );
    let linux_c = String::from_utf8_lossy(&linux.stdout);
    assert!(linux_c.contains("RAM GUI runtime common layer"));
    assert!(linux_c.contains("libX11.so.6"));
    assert!(linux_c.contains("XPutImage"));

    let windows = Command::new(ram())
        .args(["emit-c", "--target", "x86_64-pc-windows-gnu"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(
        windows.status.success(),
        "{}",
        String::from_utf8_lossy(&windows.stderr)
    );
    let win_c = String::from_utf8_lossy(&windows.stdout);
    assert!(win_c.contains("RAM GUI runtime common layer"));
    assert!(win_c.contains("CreateWindowExW"));
    assert!(win_c.contains("StretchDIBits"));

    for android in ["aarch64-linux-android", "x86_64-linux-android"] {
        let out = Command::new(ram())
            .args(["emit-c", "--target", android])
            .arg(&file)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let c = String::from_utf8_lossy(&out.stdout);
        assert!(c.contains("RAM_GUI_ANDROID_NATIVE"));
        assert!(c.contains("ANativeWindow_lock"));
    }
    for ios in ["aarch64-apple-ios", "aarch64-apple-ios-sim"] {
        let out = Command::new(ram())
            .args(["emit-c", "--target", ios])
            .arg(&file)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let c = String::from_utf8_lossy(&out.stdout);
        assert!(c.contains("RAM platform runtime: POSIX"));
        assert!(c.contains("RAM_GUI_IOS_UIKIT"));
        assert!(c.contains("RamGuiIosView"));
    }
}
