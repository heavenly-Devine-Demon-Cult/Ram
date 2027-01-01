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

const WIDGETS_OUT: &str = "size=260x160\ninner=208x74\nfocus=1\nhit=1\nchecksum=1505157091\n";
const WIDGETS_OUT_SANSKRIT: &str =
    "maap=260x160\nkoshtha=208x74\nkendra=1\nbindu=1\nchitra_anksha=1505157091\n";

#[test]
fn gui_widget_examples_match_in_both_modes_and_languages() {
    let english = example("gui_widgets_en.ram");
    let sanskrit = example("gui_widgets.ram");
    let (ok, out, err) = run_file(&english);
    assert!(ok, "interpreter English widgets failed: {err}");
    assert_eq!(out, WIDGETS_OUT);
    let (ok, out, err) = run_file(&sanskrit);
    assert!(ok, "interpreter Sanskrit widgets failed: {err}");
    assert_eq!(out, WIDGETS_OUT_SANSKRIT);
    if let Some((ok, native, err)) = build_and_run_headless("widgets", &english) {
        assert!(ok, "native widgets failed: {err}");
        assert_eq!(native, WIDGETS_OUT);
    }
}

const TOOLKIT_PROBE_SRC: &str = r#"agama "std:gui" as gui
let dark = gui.theme_dark()
let light = gui.theme_light()
println("theme=", gui.color_r(dark.background), ",", gui.color_g(dark.background), ",", gui.color_b(dark.background), "|", gui.color_r(light.background), ",", gui.color_g(light.background), ",", gui.color_b(light.background))
let r = gui.rect(10, 20, 100, 40)
println("contains=", gui.rect_contains(r, 10, 20), " ", gui.rect_contains(r, 110, 60), " ", gui.rect_contains(r, 109, 59), " ", gui.rect_contains(gui.rect(0, 0, 0, 5), 0, 0))
let inset = gui.rect_inset(r, 5)
println("inset=", inset.x, ",", inset.y, ",", inset.width, ",", inset.height, "|", gui.rect_inset(gui.rect(0, 0, 4, 3), 9).width, ",", gui.rect_inset(gui.rect(0, 0, 4, 3), 9).height)
let sides = gui.rect_inset_sides(r, 2, 4, 6, 8)
println("sides=", sides.x, ",", sides.y, ",", sides.width, ",", sides.height)
let b = gui.rect(0, 0, 300, 100)
let cell = gui.grid_cell(b, 4, 2, 2, 5, 10)
println("grid=", cell.x, ",", cell.y, ",", cell.width, ",", cell.height, "|", gui.grid_cell(b, 0, 0, 1, -1, -1).width, ",", gui.grid_index_at(b, 4, 2, cell.x + 1, cell.y + 1, 5, 10))
println("cols=", gui.responsive_columns(b, 70, 6, 4, 4), "|", gui.responsive_columns(gui.rect(0, 0, 50, 50), 70, 6, 4, 4), "|", gui.touch_target())
let mut f = gui.focus_new(3)
f = gui.focus_prev(f)
println("focus=", gui.focus_index(f), ",", gui.focus_count(f))
f = gui.focus_next(f)
println("focus2=", gui.focus_index(f), "|", gui.focus_index(gui.focus_with(0 - 1, 3)), "|", gui.focus_index(gui.focus_set(f, 8)), "|", gui.focus_count(gui.focus_new(0 - 2)))
println("fit=", gui.text_fit("abcdefghij", 60, 1), "|", gui.text_fit("abc", 60, 1), "|", gui.text_fit("abc", 0, 2), "|", gui.text_width("abcdefghij", 1))
let tr = gui.rect(10, 20, 100, 40)
println("textxy=", gui.text_x(tr, "abc", 1, gui.align_left()), ",", gui.text_x(tr, "abc", 1, gui.align_center()), ",", gui.text_x(tr, "abc", 1, gui.align_right()), "|", gui.text_y(tr, 1, gui.valign_top()), ",", gui.text_y(tr, 1, gui.valign_middle()), ",", gui.text_y(tr, 1, gui.valign_bottom()))
let c = match gui.canvas_new(120, 60) {
    Result.Ok(c) => c
    Result.Err(_) => gui.Canvas { width: 1, height: 1, pixels: [0] }
}
gui.canvas_clear(c, gui.rgb(10, 20, 30))
gui.panel(c, dark, gui.rect(4, 4, 112, 52))
gui.panel_titled(c, light, gui.rect(8, 8, 50, 40), "Light", 1)
gui.label(c, dark, gui.rect(60, 8, 48, 14), "Label", 1, gui.align_right())
gui.button(c, dark, gui.rect(60, 26, 48, 20), "Ok", 1, true, false, false)
gui.button_accent(c, dark, gui.rect(60, 48, 48, 6), "+", 1, false, true, false)
println("checksum=", gui.canvas_checksum(c))
"#;
const TOOLKIT_PROBE_OUT: &str = "theme=15,23,42|241,245,249\ncontains=true false true false\ninset=15,25,90,30|0,0\nsides=12,24,92,28\ngrid=152,10,66,37|0,2\ncols=3|1|44\nfocus=2,3\nfocus2=0|2|2|0\nfit=abcde...|abc||69\ntextxy=10,50,90|20,35,51\nchecksum=427169662\n";

#[test]
fn gui_ui_toolkit_layout_text_and_focus_match_native() {
    let dir = workdir("gui_ui_toolkit_src");
    let file = dir.join("main.ram");
    fs::write(&file, TOOLKIT_PROBE_SRC).unwrap();
    let (ok, out, err) = run_with_headless(&file);
    assert!(ok, "interpreter UI toolkit probe failed: {err}");
    assert_eq!(out, TOOLKIT_PROBE_OUT);
    if let Some((ok, native, err)) = build_and_run_headless("toolkit", &file) {
        assert!(ok, "native UI toolkit probe failed: {err}");
        assert_eq!(native, TOOLKIT_PROBE_OUT);
    }
}

fn project_cmd(dir: &Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(ram())
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n"),
    )
}

#[test]
fn gui_project_template_builds_and_tests_in_both_modes() {
    let parent = workdir("gui_project_parent");
    let target = parent.join("gui_app");
    let out = Command::new(ram())
        .arg("new")
        .arg(&target)
        .args(["--template", "gui"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ram new --template gui failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(target.join("ram.toml").exists());
    assert!(target.join("src/main.ram").exists());
    assert!(target.join("tests/gui_test.ram").exists());
    assert!(target.join("examples/hello.ram").exists());
    let main_text = fs::read_to_string(target.join("src/main.ram")).unwrap();
    assert!(main_text.contains("std:gui"));
    assert!(main_text.contains("panel_titled"));
    assert!(main_text.contains("button_accent"));

    let (ok, _, err) = project_cmd(&target, &["check", "--all"]);
    assert!(ok, "gui project check failed: {err}");

    let (ok, out, err) = project_cmd(&target, &["test"]);
    assert!(ok, "gui project tests failed: {}\n{}", out, err);
    assert!(
        out.contains("2 passed; 0 failed"),
        "unexpected test summary: {out}"
    );

    let (ok, hello, err) = project_cmd(&target, &["run", "examples/hello.ram"]);
    assert!(ok, "gui project example failed: {err}");
    assert!(
        hello.starts_with("checksum=") && hello.ends_with('\n'),
        "unexpected example output: {hello}"
    );

    let (ok, smoke, err) = project_cmd(&target, &["run", "--", "--smoke"]);
    assert!(ok, "gui project smoke run failed: {err}");
    assert!(
        smoke.starts_with("smoke=360x220:"),
        "unexpected smoke output: {smoke}"
    );

    let (ok, _, err) = project_cmd(&target, &["build"]);
    assert!(ok, "gui project build failed: {err}");
    let exe = target.join("target").join(if cfg!(windows) {
        "gui_app.exe"
    } else {
        "gui_app"
    });
    assert!(exe.exists(), "missing built executable {}", exe.display());
    let native = Command::new(&exe)
        .arg("--smoke")
        .env("RAM_GUI_HEADLESS", "1")
        .output()
        .unwrap();
    assert!(
        native.status.success(),
        "native gui project smoke failed: {}",
        String::from_utf8_lossy(&native.stderr)
    );
    let native_out = String::from_utf8_lossy(&native.stdout).replace("\r\n", "\n");
    assert_eq!(native_out, smoke, "interpreter/native smoke mismatch");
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

const EVENT_EDGES_SRC: &str = r#"agama "std:gui" as gui

let w = match gui.window_new("edge", 64, 32) {
    Result.Ok(x) => x,
    Result.Err(e) => { println("create_err=", e); gui.Window { id: 0 } }
}
println("invalid_kind=", gui.window_inject_event(w, 0, 0, 0, 0, 0), ",", gui.window_inject_event(w, 15, 0, 0, 0, 0))
println("invalid_text=", gui.window_inject_event(w, 10, 0 - 1, 0, 0, 0), ",", gui.window_inject_event(w, 10, 55296, 0, 0, 0), ",", gui.window_inject_event(w, 10, 57343, 0, 0, 0), ",", gui.window_inject_event(w, 10, 1114112, 0, 0, 0))
gui.window_inject_event(w, 5, 1, 2, 3, 4)
match gui.window_poll(w, 0) {
    gui.Event.PointerUp(x, y, b, d) => println("pointer_up=", x, ",", y, ",", b, ",", d),
    _ => println("unexpected")
}
gui.window_inject_event(w, 6, 7, 8, 5, 0)
match gui.window_poll(w, 0) {
    gui.Event.PointerMove(x, y, b) => println("pointer_move=", x, ",", y, ",", b),
    _ => println("unexpected")
}
gui.window_inject_event(w, 9, 2, 3, 0, 0)
match gui.window_poll(w, 0) {
    gui.Event.KeyUp(code, mods) => println("key_up=", code, ",", mods),
    _ => println("unexpected")
}
gui.window_inject_event(w, 11, 0, 0, 0, 0)
match gui.window_poll(w, 0) {
    gui.Event.FocusIn => println("focus_in"),
    _ => println("unexpected")
}
gui.window_inject_event(w, 12, 0, 0, 0, 0)
match gui.window_poll(w, 0) {
    gui.Event.FocusOut => println("focus_out"),
    _ => println("unexpected")
}
gui.window_inject_event(w, 13, 0, 0, 0, 0)
match gui.window_poll(w, 0) {
    gui.Event.Pause => println("pause"),
    _ => println("unexpected")
}
gui.window_inject_event(w, 14, 0, 0, 0, 0)
match gui.window_poll(w, 0) {
    gui.Event.Resume => println("resume"),
    _ => println("unexpected")
}
gui.window_inject_event(w, 10, 2344, 0, 0, 0)
match gui.window_poll(w, 0) {
    gui.Event.Text(s) => println("deva=", codepoint(s, 0), ",", len(s)),
    _ => println("unexpected")
}
gui.window_inject_event(w, 10, 128512, 0, 0, 0)
match gui.window_poll(w, 0) {
    gui.Event.Text(s) => println("emoji=", codepoint(s, 0), ",", len(s)),
    _ => println("unexpected")
}
let clip = "नमस्ते 😀"
println("clip=", gui.window_clipboard_set(w, clip), ",", gui.window_clipboard_get(w) == clip, ",", len(gui.window_clipboard_get(w)))
gui.window_destroy(w)
"#;

const EVENT_EDGES_OUT: &str = concat!(
    "invalid_kind=false,false\n",
    "invalid_text=false,false,false,false\n",
    "pointer_up=1,2,3,4\n",
    "pointer_move=7,8,5\n",
    "key_up=2,3\n",
    "focus_in\n",
    "focus_out\n",
    "pause\n",
    "resume\n",
    "deva=2344,1\n",
    "emoji=128512,1\n",
    "clip=true,true,8\n",
);

#[test]
fn gui_event_edges_unicode_and_invalid_payloads_match_native() {
    let dir = workdir("gui_event_edges_src");
    let file = dir.join("main.ram");
    fs::write(&file, EVENT_EDGES_SRC).unwrap();
    let (ok, out, err) = run_with_headless(&file);
    assert!(ok, "interpreter event edges failed: {err}");
    assert_eq!(out, EVENT_EDGES_OUT);
    if let Some((ok, native, err)) = build_and_run_headless("event_edges", &file) {
        assert!(ok, "native event edges failed: {err}");
        assert_eq!(native, EVENT_EDGES_OUT);
    }
}

const LIFECYCLE_STRESS_SRC: &str = r#"agama "std:gui" as gui

let mut passed = 0
let mut i = 0
while i < 40 {
    let width = 4 + i % 7
    let height = 3 + i % 5
    let w = match gui.window_new("stress", width, height) {
        Result.Ok(x) => x,
        Result.Err(e) => { println("create_err=", e); gui.Window { id: 0 } }
    }
    let c = match gui.canvas_new(width, height) {
        Result.Ok(x) => x,
        Result.Err(e) => { println("canvas_err=", e); gui.Canvas { width: 1, height: 1, pixels: [0] } }
    }
    gui.canvas_clear(c, gui.rgb(i % 255, 10, 20))
    match gui.window_present(w, c) {
        Result.Ok(ok) => {
            if ok { passed += 1; }
        },
        Result.Err(e) => { println("present_err=", e); }
    }
    let nw = width + 1
    let nh = height + 1
    match gui.window_resize(w, nw, nh) {
        Result.Ok(ok) => {
            if ok { passed += 10; }
        },
        Result.Err(e) => { println("resize_err=", e); }
    }
    match gui.window_poll(w, 0) {
        gui.Event.Resize(rw, rh) => {
            if rw == nw && rh == nh { passed += 100; }
        },
        _ => { println("resize_event_missing"); }
    }
    let mut j = 0
    while j < 64 {
        gui.window_inject_event(w, 4, j, 0, 1, 1)
        j += 1
    }
    let mut sum = 0
    let mut k = 0
    while k < 40 {
        match gui.window_poll(w, 0) {
            gui.Event.PointerDown(x, _, _, _) => { sum += x; },
            _ => { println("queue_missing_first"); }
        }
        k += 1
    }
    j = 0
    while j < 64 {
        gui.window_inject_event(w, 4, j + 100, 0, 1, 1)
        j += 1
    }
    k = 0
    while k < 88 {
        match gui.window_poll(w, 0) {
            gui.Event.PointerDown(x, _, _, _) => { sum += x; },
            _ => { println("queue_missing_second"); }
        }
        k += 1
    }
    if sum == 10432 { passed += 1000; }
    if gui.window_clipboard_set(w, "clip") && gui.window_clipboard_get(w) == "clip" { passed += 10000; }
    let wid = w.id
    gui.window_destroy(w)
    let (dw, dh) = gui.window_size(w)
    if dw == 0 && dh == 0 { passed += 100000; }
    if !(gui.window_scale(gui.Window { id: wid }) > 0.0) { passed += 1000000; }
    i += 1
}
println("passed=", passed)
println("platform=", gui.platform())
"#;

const LIFECYCLE_STRESS_OUT: &str = "passed=44444440\nplatform=headless\n";

#[test]
fn gui_headless_lifecycle_stress_resize_and_queue_reuse_match_native() {
    let dir = workdir("gui_lifecycle_stress_src");
    let file = dir.join("main.ram");
    fs::write(&file, LIFECYCLE_STRESS_SRC).unwrap();
    let (ok, out, err) = run_with_headless(&file);
    assert!(ok, "interpreter lifecycle stress failed: {err}");
    assert_eq!(out, LIFECYCLE_STRESS_OUT);
    if let Some((ok, native, err)) = build_and_run_headless("lifecycle_stress", &file) {
        assert!(ok, "native lifecycle stress failed: {err}");
        assert_eq!(native, LIFECYCLE_STRESS_OUT);
    }
}

const RENDER_EDGES_SRC: &str = r#"agama "std:gui" as gui

let c = match gui.canvas_new(33, 17) {
    Result.Ok(x) => x,
    Result.Err(e) => { println("canvas_err=", e); gui.Canvas { width: 1, height: 1, pixels: [0] } }
}
gui.canvas_clear(c, gui.rgba(10, 20, 30, 200))
gui.canvas_fill_rect(c, 0 - 5, 0 - 3, 12, 8, gui.rgb(200, 50, 25))
gui.canvas_fill_rect(c, 28, 12, 20, 20, gui.rgba(50, 200, 250, 128))
gui.canvas_rect(c, 0 - 2, 0 - 2, 10, 8, gui.rgb(255, 255, 255))
gui.canvas_frame(c, 4, 3, 12, 9, 2, gui.rgba(240, 180, 40, 128))
gui.canvas_line(c, 0 - 4, 3, 36, 3, gui.rgb(0, 255, 0))
gui.canvas_line(c, 5, 0 - 3, 5, 25, gui.rgb(0, 128, 255))
gui.canvas_circle(c, 20, 9, 0, gui.rgb(255, 0, 255))
gui.canvas_circle(c, 20, 9, 4, gui.rgba(255, 0, 255, 128))
gui.canvas_fill_circle(c, 25, 8, 3, gui.rgb(255, 255, 0))
gui.canvas_fill_circle(c, 25, 8, 0 - 4, gui.rgb(0, 0, 0))
gui.canvas_fill_rect(c, 0, 0, 0, 5, gui.rgb(255, 0, 0))
let src = match gui.canvas_new(4, 4) {
    Result.Ok(x) => x,
    Result.Err(e) => gui.Canvas { width: 1, height: 1, pixels: [0] }
}
gui.canvas_clear(src, gui.rgba(40, 80, 120, 160))
gui.canvas_fill_rect(src, 1, 1, 2, 2, gui.rgb(0, 200, 0))
gui.canvas_blit(c, 27, 3, src)
gui.canvas_blit(c, 0 - 2, 10, src)
gui.canvas_text(c, 0 - 2, 12, "AB", gui.rgb(255, 255, 255), 1)
gui.canvas_text(c, 30, 0 - 2, "Z", gui.rgb(0, 255, 255), 16)
let dark = gui.theme_dark()
gui.panel(c, dark, gui.rect(0 - 3, 11, 10, 10))
gui.button(c, dark, gui.rect(26, 10, 5, 4), "Ok", 1, true, false, false)
gui.button(c, dark, gui.rect(26, 14, 5, 2), "Ok", 2, false, true, false)
println("checksum=", gui.canvas_checksum(c))
println("samples=", gui.canvas_get(c, 0, 0), ",", gui.canvas_get(c, 32, 16), ",", gui.canvas_get(c, 16, 8), ",", gui.canvas_get(c, 0, 33))
println("fit=", gui.text_fit("abcdef", 20, 1), "|", gui.text_fit("abc", 10, 1), "|", gui.text_fit("abc", 11, 1))
println("scale=", gui.text_width("A", 0), ",", gui.text_height(0), "|", gui.text_width("A", 20), ",", gui.text_height(20))
println("alpha=", gui.rgba(0 - 5, 300, 128, 0), ",", gui.rgba(10, 20, 30, 0), ",", gui.color_a(gui.rgba(1, 2, 3, 999)))
"#;

const RENDER_EDGES_OUT: &str = concat!(
    "checksum=3758794153\n",
    "samples=3358726655,544840420,2483657956,0\n",
    "fit=abc|a|a\n",
    "scale=6,9|96,144\n",
    "alpha=16744448,169090560,255\n",
);

#[test]
fn gui_renderer_clipping_scale_alpha_edges_match_native() {
    let dir = workdir("gui_render_edges_src");
    let file = dir.join("main.ram");
    fs::write(&file, RENDER_EDGES_SRC).unwrap();
    let (ok, out, err) = run_with_headless(&file);
    assert!(ok, "interpreter render edges failed: {err}");
    assert_eq!(out, RENDER_EDGES_OUT);
    if let Some((ok, native, err)) = build_and_run_headless("render_edges", &file) {
        assert!(ok, "native render edges failed: {err}");
        assert_eq!(native, RENDER_EDGES_OUT);
    }
}

const X11_LIFECYCLE_SRC: &str = r#"agama "std:gui" as gui

let mut passed = 0
let mut i = 0
while i < 12 {
    let width = 48 + i
    let height = 32 + i % 4
    let w = match gui.window_new("ram-x11", width, height) {
        Result.Ok(x) => x,
        Result.Err(e) => { println("create_err=", e); gui.Window { id: 0 } }
    }
    let c = match gui.canvas_new(width, height) {
        Result.Ok(x) => x,
        Result.Err(e) => gui.Canvas { width: 1, height: 1, pixels: [0] }
    }
    gui.canvas_clear(c, gui.rgb(12, 24, 48))
    gui.canvas_fill_rect(c, 4, 4, 8, 8, gui.rgb(240, 180, 40))
    match gui.window_present(w, c) {
        Result.Ok(ok) => {
            if ok { passed += 1; }
        },
        Result.Err(e) => { println("present_err=", e); }
    }
    let nw = width + 4
    let nh = height + 2
    match gui.window_resize(w, nw, nh) {
        Result.Ok(ok) => {
            if ok { passed += 10; }
        },
        Result.Err(e) => { println("resize_err=", e); }
    }
    let mut saw = false
    let mut tries = 0
    while tries < 50 && !saw {
        match gui.window_poll(w, 10) {
            gui.Event.Resize(rw, rh) => {
                if rw == nw && rh == nh { saw = true; }
            },
            gui.Event.Close => { tries = 50; },
            _ => {}
        }
        tries += 1
    }
    if saw { passed += 100; }
    let c2 = match gui.canvas_new(nw, nh) {
        Result.Ok(x) => x,
        Result.Err(e) => gui.Canvas { width: 1, height: 1, pixels: [0] }
    }
    gui.canvas_clear(c2, gui.rgb(20, 40, 80))
    match gui.window_present(w, c2) {
        Result.Ok(ok) => {
            if ok { passed += 1000; }
        },
        Result.Err(e) => { println("present2_err=", e); }
    }
    if gui.window_clipboard_set(w, "clip") && gui.window_clipboard_get(w) == "clip" { passed += 10000; }
    gui.window_destroy(w)
    let (dw, dh) = gui.window_size(w)
    if dw == 0 && dh == 0 { passed += 100000; }
    i += 1
}
println("platform=", gui.platform())
println("passed=", passed)
"#;

#[test]
fn gui_x11_lifecycle_stress_under_display() {
    let dir = workdir("gui_x11_lifecycle_src");
    let file = dir.join("main.ram");
    fs::write(&file, X11_LIFECYCLE_SRC).unwrap();
    let (ok, out, err) = run_with_headless(&file);
    assert!(ok, "interpreter X11 lifecycle source failed: {err}");
    assert_eq!(out, "platform=headless\npassed=1333332\n");

    if find_cc().is_none() {
        eprintln!("note: skipping native X11 lifecycle test (no C compiler found)");
        return;
    }
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("note: skipping native X11 lifecycle test (DISPLAY not set)");
        return;
    }
    let exe = dir.join("prog");
    let build = Command::new(ram())
        .arg("build")
        .arg(&file)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "ram build failed: {}",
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
        .env_remove("RAM_GUI_HEADLESS")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "native X11 lifecycle failed: {stderr}"
    );
    assert_eq!(stdout, "platform=x11\npassed=1333332\n");
}

#[test]
fn gui_stage2_widgets_match_across_interpreter_and_native() {
    let src = r#"agama "std:gui" as gui
let theme = gui.theme_dark()
let c = match gui.canvas_new(240, 200) {
    Result.Ok(c) => c,
    Result.Err(e) => gui.Canvas { width: 1, height: 1, pixels: [0] }
}
gui.canvas_clear(c, theme.background)

// Progress bar + ratio helper
gui.progress_bar_labeled(c, theme, gui.rect(10, 10, 180, 22), 75, 100, "75%", 1)
println("percent=", gui.progress_percent(50, 100))

// Checkbox (checked and unchecked)
gui.checkbox(c, theme, gui.rect(10, 42, 180, 24), true, "Enable logs", 1, true, false)
gui.checkbox(c, theme, gui.rect(10, 72, 180, 24), false, "Auto update", 1, false, true)

// Toggle switch (on and off)
gui.toggle(c, theme, gui.rect(10, 102, 180, 24), true, "Dark mode", 1, false, false)
gui.toggle(c, theme, gui.rect(10, 132, 180, 24), false, "Sound", 1, true, false)

// Slider + value mapping
let sr = gui.rect(10, 162, 101, 20)
let sv = gui.slider_value_at(sr, 60, 0, 100)
gui.slider(c, theme, sr, sv, 0, 100, true, false)
println("slider=", sv)
println("slider_min=", gui.slider_value_at(sr, -20, 0, 100))
println("slider_max=", gui.slider_value_at(sr, 999, 0, 100))

// Text input + tail fit
println("tail=", gui.text_tail_fit("abcdefghij", 35, 1))
gui.text_input(c, theme, gui.rect(120, 162, 80, 24), "hello world", "Search...", 1, true, true)

// Scrollbar + clamp
println("scroll_lo=", gui.scroll_clamp(20, 5, -3))
println("scroll_ok=", gui.scroll_clamp(20, 5, 7))
println("scroll_hi=", gui.scroll_clamp(20, 5, 99))
gui.scrollbar(c, theme, gui.rect(212, 10, 14, 176), 20, 5, 7)

println("checksum=", gui.canvas_checksum(c))
"#;
    let dir = workdir("gui_stage2_widgets");
    let file = dir.join("stage2.ram");
    fs::write(&file, src).unwrap();

    let (ok, out, err) = run_with_headless(&file);
    assert!(ok, "interpreter stage2 failed: {err}");
    assert!(out.contains("percent=50\n"), "out: {out}");
    assert!(out.contains("slider=50\n"), "out: {out}");
    assert!(out.contains("slider_min=0\n"), "out: {out}");
    assert!(out.contains("slider_max=100\n"), "out: {out}");
    assert!(out.contains("scroll_lo=0\n"), "out: {out}");
    assert!(out.contains("scroll_ok=7\n"), "out: {out}");
    assert!(out.contains("scroll_hi=15\n"), "out: {out}");
    assert!(out.contains("checksum="), "out: {out}");

    if let Some((ok, native, err)) = build_and_run_headless("stage2_widgets", &file) {
        assert!(ok, "native stage2 failed: {err}");
        assert_eq!(native, out, "interpreter vs native mismatch");
    }
}

