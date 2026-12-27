use crate::common::*;

const WIDGETS_OUT: &str = r#"top=0 shaili=1015000
selected=32001008
ansi=<ESC>[0;1;96m
[┌─ RAM TUI 0.47 ───────────┐]
[│ Shaili + widget + diff   │]
[│ [███████████████░░░░░░░] │]
[│                          │]
[└──────────────────────────┘]
[Namaste]
[Sanskrit]
[English]
diff=<ESC>[?25l<ESC>[2;3HS<ESC>[?25h
"#;

const EDGE_SRC: &str = r#"agama "std:tui" as tui

fn show(text: Str) -> Str {
    return replace(replace(replace(text, from_codepoint(27), "<ESC>"), from_codepoint(13), "<CR>"), from_codepoint(10), "<LF>")
}

match tui.screen_new(6, 2) {
    Result.Ok(s) => {
        let mut a = 0
        a = tui.attr_add(a, tui.attr_bold())
        a = tui.attr_add(a, tui.attr_underline())
        a = tui.attr_add(a, tui.attr_underline())
        likh_pankti("attrs=", a)
        let st = tui.style(tui.Color.BrightWhite, tui.Color.Red, a)
        likh_pankti("st=", st, " ansi=", show(tui.style_ansi(st)))
        likh_pankti("parts=", tui.color_code(tui.Color.BrightWhite), ":", tui.color_code(tui.Color.Black), ":", tui.color_code(tui.Color.Default))
        let fg = tui.style_fg(st, tui.Color.Green)
        let bg = tui.style_bg(fg, tui.Color.Yellow)
        let attrs = tui.style_attrs(bg, 0)
        likh_pankti("trans=", attrs / 1000000, ":", (attrs % 1000000) / 1000, ":", attrs % 1000)
        let add = tui.style_add_attr(attrs, tui.attr_reverse())
        likh_pankti("add=", add / 1000000, " ansi0=", show(tui.style_ansi(0)))
        tui.screen_set_style(s, -1, 0, st)
        tui.screen_set_style(s, 5, 1, -7)
        tui.screen_set_style(s, 0, 0, add)
        likh_pankti("styles=", tui.screen_style_at(s, -1, 0), ",", tui.screen_style_at(s, 0, 0), ",", tui.screen_style_at(s, 5, 1), ",", tui.screen_style_at(s, 9, 9))
        tui.screen_put_styled(s, -1, 0, "AB", st)
        tui.screen_put_styled(s, 4, 0, "XYZ", st)
        likh_pankti("clip=[" + tui.screen_row_trim(s, 0) + "] sty=", tui.screen_style_at(s, 0, 0), ",", tui.screen_style_at(s, 4, 0), ",", tui.screen_style_at(s, 5, 0))
        tui.screen_fill_styled(s, 0, 1, 3, 1, "", st)
        likh_pankti("fill=[" + tui.screen_row_trim(s, 1) + "] style=", tui.screen_style_at(s, 2, 1))
        tui.screen_box_styled(s, 0, 0, 1, 1, st)
        likh_pankti("frame=", show(tui.screen_frame(s)))
        let prev = tui.screen_copy(s)
        likh_pankti("same=", len(tui.screen_diff(prev, s)))
        tui.screen_put(s, 1, 0, "b")
        likh_pankti("one=", show(tui.screen_diff(prev, s)))
        tui.screen_put(s, 2, 0, "c")
        likh_pankti("two=", show(tui.screen_diff(prev, s)))
        let base = tui.screen_copy(s)
        tui.screen_set_style(s, 3, 0, st)
        likh_pankti("styleonly=", show(tui.screen_diff(base, s)))
        match tui.screen_new(1, 1) {
            Result.Ok(other) => { likh_pankti("resize=", show(tui.screen_diff(prev, other))) }
            Result.Err(message) => { likh_pankti(message) }
        }
    }
    Result.Err(message) => { likh_pankti(message) }
}

match tui.screen_new(10, 4) {
    Result.Ok(w) => {
        let st = tui.style(tui.Color.Yellow, tui.Color.Default, tui.attr_add(0, tui.attr_bold()))
        likh_pankti("wrap0=", tui.screen_wrap(w, 0, 0, 0, 2, "abc", 0), ":", tui.screen_wrap(w, 0, 0, 2, 0, "abc", 0), ":", tui.screen_wrap(w, 0, 0, 2, 2, "", 0))
        let rows = tui.screen_wrap(w, 0, 0, 3, 3, "ab\ncdefg", st)
        likh_pankti("wrap=", rows, " r0=[" + tui.screen_row_trim(w, 0) + "] r1=[" + tui.screen_row_trim(w, 1) + "] r2=[" + tui.screen_row_trim(w, 2) + "] sty=", tui.screen_style_at(w, 0, 0))
        tui.screen_clear(w)
        tui.screen_panel(w, 0, 0, 4, 2, "title", st)
        likh_pankti("panel=[" + tui.screen_row_trim(w, 0) + "]")
        tui.screen_progress(w, 0, 0, 4, -5, 10, st)
        likh_pankti("prog0=[" + tui.screen_row_trim(w, 0) + "]")
        tui.screen_progress(w, 0, 0, 4, 99, 10, st)
        likh_pankti("progmax=[" + tui.screen_row_trim(w, 0) + "] st=", tui.screen_style_at(w, 1, 0), ",", tui.screen_style_at(w, 3, 0))
        tui.screen_progress(w, 0, 0, 2, 3, 4, st)
        likh_pankti("prog2=[" + tui.screen_row_trim(w, 0) + "]")
        let empty: [Str] = []
        likh_pankti("empty=", tui.screen_list(w, 0, 1, 5, 2, empty, 3, 9, 0, st))
        let items = ["a", "b", "c", "d"]
        likh_pankti("list=", tui.screen_list(w, 0, 1, 5, 2, items, 3, 0, 0, st), " r1=[" + tui.screen_row_trim(w, 1) + "] r2=[" + tui.screen_row_trim(w, 2) + "] sty=", tui.screen_style_at(w, 0, 1), ",", tui.screen_style_at(w, 0, 2))
    }
    Result.Err(message) => { likh_pankti(message) }
}
"#;

const EDGE_OUT: &str = r#"attrs=9
st=9016002 ansi=<ESC>[0;1;4;97;41m
parts=16:1:0
trans=0:3:4
add=32 ansi0=<ESC>[0m
styles=0,32003004,0,0
clip=[B   XY] sty=9016002,9016002,9016002
fill=[] style=9016002
frame=<ESC>[?25l<ESC>[H<ESC>[0;1;4;97;41mB<ESC>[0m   <ESC>[0;1;4;97;41mXY<ESC>[0m<ESC>[K<CR><LF><ESC>[0;1;4;97;41m   <ESC>[0m   <ESC>[K<ESC>[J<ESC>[?25h
same=0
one=<ESC>[?25l<ESC>[1;2Hb<ESC>[?25h
two=<ESC>[?25l<ESC>[1;2Hbc<ESC>[?25h
styleonly=<ESC>[?25l<ESC>[1;4H<ESC>[0;1;4;97;41m <ESC>[0m<ESC>[?25h
resize=<ESC>[?25l<ESC>[H <ESC>[K<ESC>[J<ESC>[?25h
wrap0=0:0:0
wrap=3 r0=[ab] r1=[cde] r2=[fg] sty=1004000
panel=[┌──┐]
prog0=[[░░]]
progmax=[[██]] st=1004000,0
prog2=[[]█]]
empty=0
list=2 r1=[c] r2=[d] sty=0,1004000
"#;

const EVENT_SRC: &str = r#"agama "std:tui" as tui

let mut i = 0
while i < 14 {
    likh_pankti(tui.event_name(tui.read_event(100)))
    i += 1
}
"#;

const EVENT_OUT: &str = r#"key:char:a
focus:true
focus:false
mouse:press:0:11:4
mouse:release:0:11:4
mouse:drag:0:2:1
mouse:move:3:2:1
mouse:scroll-up:0:1:1
mouse:scroll-down:1:1:1
paste:नमस्ते ok
key:up
key:delete
key:escape
timeout
"#;

const EVENT_INPUT: &str = "a\x1b[I\x1b[O\x1b[<0;12;5M\x1b[<0;12;5m\x1b[<32;3;2M\x1b[<35;3;2M\x1b[<64;2;2M\x1b[<65;2;2M\x1b[200~नमस्ते ok\x1b[201~\x1b[A\x1b[3~\x1b";

#[test]
fn tui_widgets_examples_match_in_both_modes() {
    for name in ["tui_widgets", "tui_widgets_en"] {
        let path = example(&format!("{}.ram", name));
        let (cok, _, cerr) = check_file(&path);
        assert!(cok, "ram check failed for {}: {}", name, cerr);
        let (i_ok, i_out, i_err) = run_file(&path);
        assert!(i_ok, "interpreter failed for {}: {}", name, i_err);
        assert_eq!(i_out, WIDGETS_OUT, "interpreter output for {}", name);
        if let Some((n_ok, n_out, n_err)) = build_and_run(name, &path) {
            assert!(n_ok, "native failed for {}: {}", name, n_err);
            assert_eq!(n_out, i_out, "native output differs for {}", name);
        }
    }
}

#[test]
fn tui_stage2_styles_diff_and_widgets_edge_cases_match_in_both_modes() {
    let (i_ok, i_out, i_err) = run_src("tui_v2_edges", EDGE_SRC);
    assert!(i_ok, "interpreter failed: {}", i_err);
    assert_eq!(i_out, EDGE_OUT);
    if let Some((n_ok, n_out, n_err)) = build_and_run_src("tui_v2_edges", EDGE_SRC) {
        assert!(n_ok, "native failed: {}", n_err);
        assert_eq!(n_out, i_out);
    }
}

fn run_native_stdin(name: &str, src: &str, input: &str) -> Option<(Option<i32>, String, String)> {
    let dir = workdir(&format!("tui_v2_native_{}", name));
    let file = dir.join("main.ram");
    fs::write(&file, src).unwrap();
    let exe = build_exe(name, &file)?;
    Some(run_io(Command::new(exe), Some(input)))
}

#[test]
fn tui_stage2_events_decode_in_both_modes() {
    let dir = workdir("tui_v2_events");
    let file = dir.join("main.ram");
    fs::write(&file, EVENT_SRC).unwrap();
    let mut run = Command::new(ram());
    run.arg("run").arg(&file);
    let (i_code, i_out, i_err) = run_io(run, Some(EVENT_INPUT));
    assert_eq!(i_code, Some(0), "interpreter failed: {}", i_err);
    assert_eq!(i_out, EVENT_OUT);
    if let Some((n_code, n_out, n_err)) = run_native_stdin("tui_v2_events", EVENT_SRC, EVENT_INPUT)
    {
        assert_eq!(n_code, Some(0), "native failed: {}", n_err);
        assert_eq!(n_out, i_out);
    }
}
