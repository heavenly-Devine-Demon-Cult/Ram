//! Native code generation for the 0.41 system/data standard-library builtins.

use super::*;

impl Cg {
    fn std_check(&self, args: &[Expr], n: usize, label: &str, line: usize) -> Result<(), String> {
        if args.len() != n {
            return Err(format!(
                "{}: {} expects {} argument(s), got {}",
                line,
                label,
                n,
                args.len()
            ));
        }
        Ok(())
    }

    fn std_str(
        &mut self,
        arg: &Expr,
        label: &str,
        what: &str,
        line: usize,
    ) -> Result<String, String> {
        let (c, t) = self.emit_expr(arg)?;
        if t != CType::Str {
            return Err(format!(
                "{}: {} expects {}, found {}",
                line,
                label,
                what,
                t.name()
            ));
        }
        Ok(c)
    }

    fn std_int(
        &mut self,
        arg: &Expr,
        label: &str,
        what: &str,
        line: usize,
    ) -> Result<String, String> {
        let (c, t) = self.emit_expr(arg)?;
        if t != CType::Int {
            return Err(format!(
                "{}: {} expects {}, found {}",
                line,
                label,
                what,
                t.name()
            ));
        }
        Ok(c)
    }

    fn std_int_arr(&mut self, arg: &Expr, label: &str, line: usize) -> Result<String, String> {
        let (c, t) = self.emit_expr(arg)?;
        if t != CType::ArrInt {
            return Err(format!(
                "{}: {} expects an [Int] array, found {}",
                line,
                label,
                t.name()
            ));
        }
        Ok(c)
    }

    fn std_str_arr(&mut self, arg: &Expr, label: &str, line: usize) -> Result<String, String> {
        let (c, t) = self.emit_expr(arg)?;
        if t != CType::ArrStr {
            return Err(format!(
                "{}: {} expects a [Str] array, found {}",
                line,
                label,
                t.name()
            ));
        }
        Ok(c)
    }

    fn std_option_str(&mut self, ptr: &str) -> (String, CType) {
        let et = self.builtin_enum_ct("Option", &[CType::Str]);
        let etn = et.c_name();
        let otmp = self.fresh("sopt");
        let code = format!(
            "({{ const char* __stdp = {ptr}; {etn} {otmp} = {{0}}; if (__stdp) {{ {otmp}.tag = 0; {otmp}.p0 = (uint64_t)(uintptr_t)__stdp; }} else {{ {otmp}.tag = 1; }} {otmp}; }})"
        );
        (code, et)
    }

    fn std_option_iarr(&mut self, ptr: &str) -> (String, CType) {
        let et = self.builtin_enum_ct("Option", &[CType::ArrInt]);
        let etn = et.c_name();
        let otmp = self.fresh("aopt");
        let code = format!(
            "({{ RamArr* __stdp = {ptr}; {etn} {otmp} = {{0}}; if (__stdp) {{ {otmp}.tag = 0; {otmp}.p0 = (uint64_t)(uintptr_t)__stdp; }} else {{ {otmp}.tag = 1; }} {otmp}; }})"
        );
        (code, et)
    }

    /// Build a `Result<ok, Str>` value from a boolean status, an `ok` payload
    /// expression and a `const char*` error variable. Used by the socket
    /// builtins, whose C helpers all report errors through an out pointer.
    fn std_result_expr(
        &mut self,
        ok: CType,
        cond: &str,
        ok_value: &str,
        err: &str,
    ) -> (String, CType) {
        let et = self.builtin_enum_ct("Result", &[ok, CType::Str]);
        let etn = et.c_name();
        let rtmp = self.fresh("res");
        let code = format!(
            "({{ {etn} {rtmp} = {{0}}; if ({cond}) {{ {rtmp}.tag = 0; {rtmp}.p0 = {}; }} else {{ {rtmp}.tag = 1; {rtmp}.p0 = (uint64_t)(uintptr_t)({err}); }} {rtmp}; }})",
            store_u64(ok, ok_value)
        );
        (code, et)
    }

    pub(crate) fn emit_stdlib_builtin(
        &mut self,
        canon: &str,
        args: &[Expr],
        line: usize,
    ) -> Result<Option<(String, CType)>, String> {
        let result = match canon {
            "term_is_tty" => {
                let label = "`term_is_tty`/`tty_asti`";
                self.std_check(args, 0, label, line)?;
                ("ram_term_is_tty()".to_string(), CType::Bool)
            }
            "term_enter_raw" => {
                let label = "`term_enter_raw`/`tty_raw_pravesh`";
                self.std_check(args, 0, label, line)?;
                ("ram_term_enter_raw()".to_string(), CType::Bool)
            }
            "term_leave_raw" => {
                let label = "`term_leave_raw`/`tty_raw_nirgam`";
                self.std_check(args, 0, label, line)?;
                (
                    "({{ ram_term_leave_raw(); (void)0; }})".to_string(),
                    CType::Unit,
                )
            }
            "term_size" => {
                let label = "`term_size`/`tty_maap`";
                self.std_check(args, 0, label, line)?;
                let cols = self.fresh("cols");
                let rows = self.fresh("rows");
                let tup = self.fresh("size");
                let tuple_ct =
                    CType::Tuple(Box::leak(vec![CType::Int, CType::Int].into_boxed_slice()));
                (
                    format!(
                        "({{ int64_t {cols} = 80; int64_t {rows} = 24; RamTuple* {tup} = ram_tuple_new(2); ram_term_size(&{cols}, &{rows}); {tup}->data[0] = {}; {tup}->data[1] = {}; {tup}; }})",
                        store_u64(CType::Int, &cols),
                        store_u64(CType::Int, &rows)
                    ),
                    tuple_ct,
                )
            }
            "term_read_byte" => {
                let label = "`term_read_byte`/`tty_ank_path`";
                self.std_check(args, 1, label, line)?;
                let timeout = self.std_int(&args[0], label, "an Int timeout in ms", line)?;
                let et = self.builtin_enum_ct("Option", &[CType::Int]);
                let etn = et.c_name();
                let btmp = self.fresh("tb");
                let otmp = self.fresh("topt");
                (
                    format!(
                        "({{ int64_t {btmp} = ram_term_read_byte({timeout}); {etn} {otmp} = {{0}}; if ({btmp} >= 0) {{ {otmp}.tag = 0; {otmp}.p0 = {}; }} else {{ {otmp}.tag = 1; }} {otmp}; }})",
                        store_u64(CType::Int, &btmp)
                    ),
                    et,
                )
            }
            "term_write" => {
                let label = "`term_write`/`tty_lekha`";
                self.std_check(args, 1, label, line)?;
                let s = self.std_str(&args[0], label, "a Str", line)?;
                (
                    format!(
                        "({{ const char* __ram_tw = {}; ram_term_write(__ram_tw); (void)0; }})",
                        s
                    ),
                    CType::Unit,
                )
            }
            "gui_platform" => {
                let label = "`gui_platform`/`gui_manch`";
                self.std_check(args, 0, label, line)?;
                ("ram_gui_platform()".to_string(), CType::Str)
            }
            "gui_window_create" => {
                let label = "`gui_window_create`/`gui_gavaksha_rachna`";
                self.std_check(args, 3, label, line)?;
                let title = self.std_str(&args[0], label, "a Str title", line)?;
                let width = self.std_int(&args[1], label, "an Int width", line)?;
                let height = self.std_int(&args[2], label, "an Int height", line)?;
                let id = self.fresh("gwin");
                let err = self.fresh("gerr");
                let ok = self.fresh("gok");
                let (res, ty) = self.std_result_expr(CType::Int, &ok, &id, &err);
                (
                    format!(
                        "({{ int64_t {id} = 0; const char* {err} = ram_gui_window_create({title}, {width}, {height}, &{id}); bool {ok} = ({err} == 0); {res}; }})"
                    ),
                    ty,
                )
            }
            "gui_window_destroy" => {
                let label = "`gui_window_destroy`/`gui_gavaksha_nash`";
                self.std_check(args, 1, label, line)?;
                let id = self.std_int(&args[0], label, "an Int window handle", line)?;
                (
                    format!("({{ ram_gui_window_destroy({id}); (void)0; }})"),
                    CType::Unit,
                )
            }
            "gui_window_set_title" => {
                let label = "`gui_window_set_title`/`gui_gavaksha_shirshak`";
                self.std_check(args, 2, label, line)?;
                let id = self.std_int(&args[0], label, "an Int window handle", line)?;
                let title = self.std_str(&args[1], label, "a Str title", line)?;
                (
                    format!("ram_gui_window_set_title({id}, {title})"),
                    CType::Bool,
                )
            }
            "gui_window_resize" => {
                let label = "`gui_window_resize`/`gui_gavaksha_maap_parivart`";
                self.std_check(args, 3, label, line)?;
                let id = self.std_int(&args[0], label, "an Int window handle", line)?;
                let width = self.std_int(&args[1], label, "an Int width", line)?;
                let height = self.std_int(&args[2], label, "an Int height", line)?;
                let err = self.fresh("gerr");
                let ok = self.fresh("gok");
                let (res, ty) = self.std_result_expr(CType::Bool, &ok, "true", &err);
                (
                    format!(
                        "({{ const char* {err} = ram_gui_window_resize({id}, {width}, {height}); bool {ok} = ({err} == 0); {res}; }})"
                    ),
                    ty,
                )
            }
            "gui_window_size" => {
                let label = "`gui_window_size`/`gui_gavaksha_maap`";
                self.std_check(args, 1, label, line)?;
                let id = self.std_int(&args[0], label, "an Int window handle", line)?;
                let w = self.fresh("gw");
                let h = self.fresh("gh");
                let tup = self.fresh("gsize");
                let tuple_ct =
                    CType::Tuple(Box::leak(vec![CType::Int, CType::Int].into_boxed_slice()));
                (
                    format!(
                        "({{ int64_t {w} = 0; int64_t {h} = 0; RamTuple* {tup} = ram_tuple_new(2); ram_gui_window_size({id}, &{w}, &{h}); {tup}->data[0] = {}; {tup}->data[1] = {}; {tup}; }})",
                        store_u64(CType::Int, &w),
                        store_u64(CType::Int, &h)
                    ),
                    tuple_ct,
                )
            }
            "gui_window_scale" => {
                let label = "`gui_window_scale`/`gui_gavaksha_gunak`";
                self.std_check(args, 1, label, line)?;
                let id = self.std_int(&args[0], label, "an Int window handle", line)?;
                (format!("ram_gui_window_scale({id})"), CType::Float)
            }
            "gui_present" => {
                let label = "`gui_present`/`gui_chitra_pradarsh`";
                self.std_check(args, 2, label, line)?;
                let id = self.std_int(&args[0], label, "an Int window handle", line)?;
                let pixels = self.std_int_arr(&args[1], label, line)?;
                let err = self.fresh("gerr");
                let ok = self.fresh("gok");
                let (res, ty) = self.std_result_expr(CType::Bool, &ok, "true", &err);
                (
                    format!(
                        "({{ const char* {err} = ram_gui_present({id}, {pixels}); bool {ok} = ({err} == 0); {res}; }})"
                    ),
                    ty,
                )
            }
            "gui_request_redraw" => {
                let label = "`gui_request_redraw`/`gui_punar_lekhan`";
                self.std_check(args, 1, label, line)?;
                let id = self.std_int(&args[0], label, "an Int window handle", line)?;
                (format!("ram_gui_request_redraw({id})"), CType::Bool)
            }
            "gui_poll_event" => {
                let label = "`gui_poll_event`/`gui_ghatana_grah`";
                self.std_check(args, 2, label, line)?;
                let id = self.std_int(&args[0], label, "an Int window handle", line)?;
                let timeout = self.std_int(&args[1], label, "an Int timeout in ms", line)?;
                let ev = self.fresh("gev");
                let tup = self.fresh("gevt");
                let tuple_ct = CType::Tuple(Box::leak(
                    vec![CType::Int, CType::Int, CType::Int, CType::Int, CType::Int]
                        .into_boxed_slice(),
                ));
                (
                    format!(
                        "({{ int64_t {ev}[5] = {{0, 0, 0, 0, 0}}; RamTuple* {tup} = ram_tuple_new(5); ram_gui_poll_event({id}, {timeout}, {ev}); {tup}->data[0] = {}; {tup}->data[1] = {}; {tup}->data[2] = {}; {tup}->data[3] = {}; {tup}->data[4] = {}; {tup}; }})",
                        store_u64(CType::Int, &format!("{ev}[0]")),
                        store_u64(CType::Int, &format!("{ev}[1]")),
                        store_u64(CType::Int, &format!("{ev}[2]")),
                        store_u64(CType::Int, &format!("{ev}[3]")),
                        store_u64(CType::Int, &format!("{ev}[4]"))
                    ),
                    tuple_ct,
                )
            }
            "gui_clipboard_get" => {
                let label = "`gui_clipboard_get`/`gui_phalak_path`";
                self.std_check(args, 1, label, line)?;
                let id = self.std_int(&args[0], label, "an Int window handle", line)?;
                (format!("ram_gui_clipboard_get({id})"), CType::Str)
            }
            "gui_clipboard_set" => {
                let label = "`gui_clipboard_set`/`gui_phalak_lekha`";
                self.std_check(args, 2, label, line)?;
                let id = self.std_int(&args[0], label, "an Int window handle", line)?;
                let text = self.std_str(&args[1], label, "a Str", line)?;
                (format!("ram_gui_clipboard_set({id}, {text})"), CType::Bool)
            }
            "gui_inject_event" => {
                let label = "`gui_inject_event`/`gui_ghatana_khip`";
                self.std_check(args, 6, label, line)?;
                let id = self.std_int(&args[0], label, "an Int window handle", line)?;
                let kind = self.std_int(&args[1], label, "an Int event kind", line)?;
                let a = self.std_int(&args[2], label, "an Int payload", line)?;
                let b = self.std_int(&args[3], label, "an Int payload", line)?;
                let c = self.std_int(&args[4], label, "an Int payload", line)?;
                let d = self.std_int(&args[5], label, "an Int payload", line)?;
                (
                    format!("ram_gui_inject_event({id}, {kind}, {a}, {b}, {c}, {d})"),
                    CType::Bool,
                )
            }
            "task_cancel" => {
                let label = "`task_cancel`/`karya_nirodh`";
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int task handle", line)?;
                (
                    format!(
                        "({{ int64_t __ram_task = {}; ram_task_cancel(__ram_task); true; }})",
                        h
                    ),
                    CType::Bool,
                )
            }
            "task_is_cancelled" => {
                let label = "`task_is_cancelled`/`karya_nirodhit`";
                self.std_check(args, 0, label, line)?;
                ("ram_task_current_cancelled()".to_string(), CType::Bool)
            }
            "task_await_timeout" => {
                let label = "`task_await_timeout`/`karya_pratiksha_avadhi`";
                self.std_check(args, 2, label, line)?;
                let h = self.std_int(&args[0], label, "an Int task handle", line)?;
                let timeout = self.std_int(&args[1], label, "an Int timeout in ms", line)?;
                let et = self.builtin_enum_ct("Option", &[CType::Int]);
                let etn = et.c_name();
                let ht = self.fresh("taskh");
                let vt = self.fresh("taskv");
                let ot = self.fresh("taskopt");
                (
                    format!(
                        "({{ int64_t {ht} = {h}; int64_t {vt} = 0; {etn} {ot} = {{0}}; if (ram_task_await_timeout({ht}, {timeout}, &{vt})) {{ {ot}.tag = 0; {ot}.p0 = {}; }} else {{ {ot}.tag = 1; }} {ot}; }})",
                        store_u64(CType::Int, &vt)
                    ),
                    et,
                )
            }
            "task_try_await" => {
                let label = "`task_try_await`/`karya_prayatna_pratiksha`";
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int task handle", line)?;
                let et = self.builtin_enum_ct("Option", &[CType::Int]);
                let etn = et.c_name();
                let ht = self.fresh("taskh");
                let vt = self.fresh("taskv");
                let ot = self.fresh("taskopt");
                (
                    format!(
                        "({{ int64_t {ht} = {h}; int64_t {vt} = 0; {etn} {ot} = {{0}}; if (ram_task_try_join({ht}, &{vt})) {{ {ot}.tag = 0; {ot}.p0 = {}; }} else {{ {ot}.tag = 1; }} {ot}; }})",
                        store_u64(CType::Int, &vt)
                    ),
                    et,
                )
            }
            "thread_spawn" => {
                let label = "`thread_spawn`/`sutra_arambh`";
                self.std_check(args, 2, label, line)?;
                let fn_name = match &args[0] {
                    Expr::Ident { name, .. } => name.clone(),
                    _ => {
                        return Err(format!(
                            "{}: {} callback must be a top-level function name",
                            line, label
                        ))
                    }
                };
                if self.generic_fns.contains_key(&fn_name) {
                    return Err(format!(
                        "{}: {} callback `{}` cannot be generic",
                        line,
                        label,
                        display_source_name(&fn_name)
                    ));
                }
                let info = self.fns.get(&fn_name).cloned().ok_or_else(|| {
                    format!(
                        "{}: {} callback `{}` must name a top-level non-extern function",
                        line,
                        label,
                        display_source_name(&fn_name)
                    )
                })?;
                if info.params.len() != 1 || info.params[0].1 != CType::Int {
                    return Err(format!(
                        "{}: {} callback `{}` must have type fn(Int) -> Unit|Int",
                        line,
                        label,
                        display_source_name(&fn_name)
                    ));
                }
                if info.ret != CType::Unit && info.ret != CType::Int {
                    return Err(format!(
                        "{}: {} callback `{}` must return Unit or Int, found {}",
                        line,
                        label,
                        display_source_name(&fn_name),
                        info.ret.name()
                    ));
                }
                let arg = self.std_int(&args[1], label, "an Int argument", line)?;
                let entry = if info.ret == CType::Int {
                    c_fn(&fn_name)
                } else {
                    let entry = format!("ram_thread_entry_{}", mangle(&fn_name));
                    if self.thread_wrappers.insert(fn_name.clone()) {
                        self.pending_wrappers.push(format!(
                            "static int64_t {}(int64_t a0) {{ {}(a0); return 0; }}\n",
                            entry,
                            c_fn(&fn_name)
                        ));
                    }
                    entry
                };
                (format!("ram_thread_spawn({}, {})", entry, arg), CType::Int)
            }
            "thread_join" => {
                let label = "`thread_join`/`sutra_milan`";
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int thread handle", line)?;
                (format!("ram_thread_join({})", h), CType::Int)
            }
            "channel_new" => {
                let label = "`channel_new`/`vahini_nava`";
                self.std_check(args, 1, label, line)?;
                let cap = self.std_int(&args[0], label, "an Int capacity", line)?;
                (format!("ram_chan_new({})", cap), CType::Int)
            }
            "channel_send" => {
                let label = "`channel_send`/`vahini_presh`";
                self.std_check(args, 2, label, line)?;
                let h = self.std_int(&args[0], label, "an Int channel handle", line)?;
                let v = self.std_int(&args[1], label, "an Int payload", line)?;
                (
                    format!(
                        "({{ int64_t __ram_ch = {}; ram_chan_send(__ram_ch, {}); (void)0; }})",
                        h, v
                    ),
                    CType::Unit,
                )
            }
            "channel_try_send" => {
                let label = "`channel_try_send`/`vahini_prayatna_presh`";
                self.std_check(args, 2, label, line)?;
                let h = self.std_int(&args[0], label, "an Int channel handle", line)?;
                let v = self.std_int(&args[1], label, "an Int payload", line)?;
                (format!("ram_chan_try_send({}, {})", h, v), CType::Bool)
            }
            "channel_recv" => {
                let label = "`channel_recv`/`vahini_grah`";
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int channel handle", line)?;
                let et = self.builtin_enum_ct("Option", &[CType::Int]);
                let etn = et.c_name();
                let ht = self.fresh("ch");
                let vt = self.fresh("cv");
                let ot = self.fresh("opt");
                (
                    format!(
                        "({{ int64_t {ht} = {h}; int64_t {vt} = 0; {etn} {ot} = {{0}}; if (ram_chan_recv({ht}, &{vt})) {{ {ot}.tag = 0; {ot}.p0 = {}; }} else {{ {ot}.tag = 1; }} {ot}; }})",
                        store_u64(CType::Int, &vt)
                    ),
                    et,
                )
            }
            "channel_try_recv" => {
                let label = "`channel_try_recv`/`vahini_prayatna_grah`";
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int channel handle", line)?;
                let et = self.builtin_enum_ct("Option", &[CType::Int]);
                let etn = et.c_name();
                let ht = self.fresh("ch");
                let vt = self.fresh("cv");
                let ot = self.fresh("opt");
                (
                    format!(
                        "({{ int64_t {ht} = {h}; int64_t {vt} = 0; {etn} {ot} = {{0}}; if (ram_chan_try_recv({ht}, &{vt})) {{ {ot}.tag = 0; {ot}.p0 = {}; }} else {{ {ot}.tag = 1; }} {ot}; }})",
                        store_u64(CType::Int, &vt)
                    ),
                    et,
                )
            }
            "channel_close" => {
                let label = "`channel_close`/`vahini_bandh`";
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int channel handle", line)?;
                (
                    format!(
                        "({{ int64_t __ram_ch = {}; ram_chan_close(__ram_ch); (void)0; }})",
                        h
                    ),
                    CType::Unit,
                )
            }
            "channel_is_closed" => {
                let label = "`channel_is_closed`/`vahini_baddha`";
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int channel handle", line)?;
                (format!("ram_chan_closed({})", h), CType::Bool)
            }
            "mutex_new" => {
                let label = "`mutex_new`/`argala_nava`";
                self.std_check(args, 0, label, line)?;
                ("ram_mutex_new()".to_string(), CType::Int)
            }
            "mutex_lock" => {
                let label = "`mutex_lock`/`argala_grah`";
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int mutex handle", line)?;
                (
                    format!(
                        "({{ int64_t __ram_m = {}; ram_mutex_lock(__ram_m); (void)0; }})",
                        h
                    ),
                    CType::Unit,
                )
            }
            "mutex_try_lock" => {
                let label = "`mutex_try_lock`/`argala_prayatna_grah`";
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int mutex handle", line)?;
                (format!("ram_mutex_try_lock({})", h), CType::Bool)
            }
            "mutex_unlock" => {
                let label = "`mutex_unlock`/`argala_mukt`";
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int mutex handle", line)?;
                (
                    format!(
                        "({{ int64_t __ram_m = {}; ram_mutex_unlock(__ram_m); (void)0; }})",
                        h
                    ),
                    CType::Unit,
                )
            }
            "atomic_new" => {
                let label = "`atomic_new`/`anu_nirman`";
                self.std_check(args, 1, label, line)?;
                let v = self.std_int(&args[0], label, "an Int initial value", line)?;
                (format!("ram_atomic_new({})", v), CType::Int)
            }
            "atomic_load" => {
                let label = "`atomic_load`/`anu_path`";
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int atomic handle", line)?;
                (format!("ram_atomic_load({})", h), CType::Int)
            }
            "atomic_store" => {
                let label = "`atomic_store`/`anu_sthap`";
                self.std_check(args, 2, label, line)?;
                let h = self.std_int(&args[0], label, "an Int atomic handle", line)?;
                let v = self.std_int(&args[1], label, "an Int value", line)?;
                (
                    format!(
                        "({{ int64_t __ram_a = {}; ram_atomic_store(__ram_a, {}); (void)0; }})",
                        h, v
                    ),
                    CType::Unit,
                )
            }
            "atomic_add" => {
                let label = "`atomic_add`/`anu_vardh`";
                self.std_check(args, 2, label, line)?;
                let h = self.std_int(&args[0], label, "an Int atomic handle", line)?;
                let d = self.std_int(&args[1], label, "an Int delta", line)?;
                (format!("ram_atomic_add({}, {})", h, d), CType::Int)
            }
            "atomic_sub" => {
                let label = "`atomic_sub`/`anu_hras`";
                self.std_check(args, 2, label, line)?;
                let h = self.std_int(&args[0], label, "an Int atomic handle", line)?;
                let d = self.std_int(&args[1], label, "an Int delta", line)?;
                (format!("ram_atomic_sub({}, {})", h, d), CType::Int)
            }
            "atomic_exchange" => {
                let label = "`atomic_exchange`/`anu_parivart`";
                self.std_check(args, 2, label, line)?;
                let h = self.std_int(&args[0], label, "an Int atomic handle", line)?;
                let v = self.std_int(&args[1], label, "an Int value", line)?;
                (format!("ram_atomic_exchange({}, {})", h, v), CType::Int)
            }
            "atomic_compare_exchange" => {
                let label = "`atomic_compare_exchange`/`anu_tulya_parivart`";
                self.std_check(args, 3, label, line)?;
                let h = self.std_int(&args[0], label, "an Int atomic handle", line)?;
                let e = self.std_int(&args[1], label, "an Int expected value", line)?;
                let d = self.std_int(&args[2], label, "an Int desired value", line)?;
                (format!("ram_atomic_cas({}, {}, {})", h, e, d), CType::Bool)
            }
            "ptr_null" => {
                self.std_check(args, 0, "`ptr_null`/`shunya_suchak`", line)?;
                ("((void*)0)".to_string(), CType::RawPtr)
            }
            "ptr_from_int" => {
                let label = "`ptr_from_int`/`ank_suchak`";
                self.std_check(args, 1, label, line)?;
                let n = self.std_int(&args[0], label, "an Int", line)?;
                (
                    format!("((void*)(uintptr_t)(int64_t)({}))", n),
                    CType::RawPtr,
                )
            }
            "ptr_to_int" => {
                let label = "`ptr_to_int`/`suchak_ank`";
                self.std_check(args, 1, label, line)?;
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::RawPtr {
                    return Err(format!(
                        "{}: {} expects a RawPtr, found {}",
                        line,
                        label,
                        t.name()
                    ));
                }
                (format!("((int64_t)(uintptr_t)({}))", c), CType::Int)
            }
            "ptr_is_null" => {
                let label = "`ptr_is_null`/`suchak_shunya`";
                self.std_check(args, 1, label, line)?;
                let (c, t) = self.emit_expr(&args[0])?;
                if t != CType::RawPtr {
                    return Err(format!(
                        "{}: {} expects a RawPtr, found {}",
                        line,
                        label,
                        t.name()
                    ));
                }
                (format!("(({}) == (void*)0)", c), CType::Bool)
            }
            "str_to_bytes" => {
                self.std_check(args, 1, "`str_to_bytes`/`akshara_ank`", line)?;
                let s = self.std_str(&args[0], "`str_to_bytes`", "a Str", line)?;
                let tmp = self.fresh("s");
                (
                    format!("({{ const char* {tmp} = {s}; ram_str_to_bytes({tmp}); }})"),
                    CType::ArrInt,
                )
            }
            "bytes_to_str" => {
                self.std_check(args, 1, "`bytes_to_str`/`ank_akshara`", line)?;
                let b = self.std_int_arr(&args[0], "`bytes_to_str`", line)?;
                let call = format!("ram_bytes_to_str_try({b})");
                let (code, ty) = self.std_option_str(&call);
                (code, ty)
            }
            "bytes_to_hex" => {
                self.std_check(args, 1, "`bytes_to_hex`/`shodashank_lekha`", line)?;
                let b = self.std_int_arr(&args[0], "`bytes_to_hex`", line)?;
                let tmp = self.fresh("b");
                (
                    format!("({{ RamArr* {tmp} = {b}; ram_bytes_to_hex({tmp}); }})"),
                    CType::Str,
                )
            }
            "hex_to_bytes" => {
                self.std_check(args, 1, "`hex_to_bytes`/`shodashank_patha`", line)?;
                let s = self.std_str(&args[0], "`hex_to_bytes`", "a Str", line)?;
                let call = format!("ram_hex_to_bytes_try({s})");
                let (code, ty) = self.std_option_iarr(&call);
                (code, ty)
            }
            "bytes_to_base64" => {
                self.std_check(args, 1, "`bytes_to_base64`/`chatusashtyank_lekha`", line)?;
                let b = self.std_int_arr(&args[0], "`bytes_to_base64`", line)?;
                let tmp = self.fresh("b");
                (
                    format!("({{ RamArr* {tmp} = {b}; ram_bytes_to_base64({tmp}); }})"),
                    CType::Str,
                )
            }
            "base64_to_bytes" => {
                self.std_check(args, 1, "`base64_to_bytes`/`chatusashtyank_patha`", line)?;
                let s = self.std_str(&args[0], "`base64_to_bytes`", "a Str", line)?;
                let call = format!("ram_base64_to_bytes_try({s})");
                let (code, ty) = self.std_option_iarr(&call);
                (code, ty)
            }
            "utf8_valid" => {
                self.std_check(args, 1, "`utf8_valid`/`utf8_pariksha`", line)?;
                let s = self.std_str(&args[0], "`utf8_valid`", "a Str", line)?;
                let tmp = self.fresh("s");
                (
                    format!("({{ const char* {tmp} = {s}; ram_utf8_valid({tmp}); }})"),
                    CType::Bool,
                )
            }
            "chars" => {
                self.std_check(args, 1, "`chars`/`varna_suchi`", line)?;
                let s = self.std_str(&args[0], "`chars`/`varna_suchi`", "a Str", line)?;
                let tmp = self.fresh("s");
                (
                    format!("({{ const char* {tmp} = {s}; ram_str_chars({tmp}); }})"),
                    CType::ArrStr,
                )
            }
            "char_len" => {
                self.std_check(args, 1, "`char_len`/`varna_sankhya`", line)?;
                let s = self.std_str(&args[0], "`char_len`/`varna_sankhya`", "a Str", line)?;
                let tmp = self.fresh("s");
                (
                    format!("({{ const char* {tmp} = {s}; ram_str_len({tmp}); }})"),
                    CType::Int,
                )
            }
            "byte_len" => {
                self.std_check(args, 1, "`byte_len`/`akshara_ank_maap`", line)?;
                let s = self.std_str(&args[0], "`byte_len`/`akshara_ank_maap`", "a Str", line)?;
                let tmp = self.fresh("s");
                (
                    format!("({{ const char* {tmp} = {s}; ram_str_byte_len({tmp}); }})"),
                    CType::Int,
                )
            }
            "substr" => {
                self.std_check(args, 3, "`substr`/`vakya_ansha`", line)?;
                let s = self.std_str(&args[0], "`substr`/`vakya_ansha`", "a Str", line)?;
                let start =
                    self.std_int(&args[1], "`substr`/`vakya_ansha`", "an Int start", line)?;
                let length =
                    self.std_int(&args[2], "`substr`/`vakya_ansha`", "an Int length", line)?;
                let ts = self.fresh("s");
                let ta = self.fresh("start");
                let tl = self.fresh("len");
                (
                    format!(
                        "({{ const char* {ts} = {s}; int64_t {ta} = {start}; int64_t {tl} = {length}; ram_str_substr({ts}, {ta}, {tl}); }})"
                    ),
                    CType::Str,
                )
            }
            "path_join" => {
                self.std_check(args, 2, "`path_join`/`marg_yojay`", line)?;
                let a = self.std_str(&args[0], "`path_join`", "a Str path", line)?;
                let b = self.std_str(&args[1], "`path_join`", "a Str path", line)?;
                let ta = self.fresh("pa");
                let tb = self.fresh("pb");
                (
                    format!(
                        "({{ const char* {ta} = {a}; const char* {tb} = {b}; ram_path_join({ta}, {tb}); }})"
                    ),
                    CType::Str,
                )
            }
            "path_basename" | "path_dirname" | "path_extension" | "path_normalize" => {
                let (label, helper) = match canon {
                    "path_basename" => ("`path_basename`/`marg_anta_nama`", "ram_path_basename"),
                    "path_dirname" => ("`path_dirname`/`marg_adi`", "ram_path_dirname"),
                    "path_extension" => ("`path_extension`/`marg_uttara`", "ram_path_extension"),
                    _ => ("`path_normalize`/`marg_shodhay`", "ram_path_normalize"),
                };
                self.std_check(args, 1, label, line)?;
                let s = self.std_str(&args[0], label, "a Str path", line)?;
                let tmp = self.fresh("p");
                (
                    format!("({{ const char* {tmp} = {s}; {helper}({tmp}); }})"),
                    CType::Str,
                )
            }
            "list_dir" => {
                self.std_check(args, 1, "`list_dir`/`koshtha_suchi`", line)?;
                let s = self.std_str(&args[0], "`list_dir`", "a Str path", line)?;
                let tmp = self.fresh("p");
                (
                    format!("({{ const char* {tmp} = {s}; ram_list_dir({tmp}); }})"),
                    CType::ArrStr,
                )
            }
            "make_dir" | "make_dir_all" | "remove_dir" | "remove_dir_all" | "set_cwd" => {
                let (label, helper) = match canon {
                    "make_dir" => ("`make_dir`/`koshtha_kuru`", "ram_make_dir"),
                    "make_dir_all" => ("`make_dir_all`/`koshtha_sarvam_kuru`", "ram_make_dir_all"),
                    "remove_dir" => ("`remove_dir`/`koshtha_apanay`", "ram_remove_dir"),
                    "remove_dir_all" => (
                        "`remove_dir_all`/`koshtha_sarvam_apanay`",
                        "ram_remove_dir_all",
                    ),
                    _ => ("`set_cwd`/`vartaman_marg_sthapay`", "ram_set_cwd"),
                };
                self.std_check(args, 1, label, line)?;
                let s = self.std_str(&args[0], label, "a Str path", line)?;
                let tmp = self.fresh("p");
                (
                    format!("({{ const char* {tmp} = {s}; {helper}({tmp}); (void)0; }})"),
                    CType::Unit,
                )
            }
            "rename_path" | "copy_file" => {
                let (label, helper) = if canon == "rename_path" {
                    ("`rename_path`/`marg_nama_parivartay`", "ram_rename_path")
                } else {
                    ("`copy_file`/`patra_pratilipi`", "ram_copy_file")
                };
                self.std_check(args, 2, label, line)?;
                let a = self.std_str(&args[0], label, "a Str path", line)?;
                let b = self.std_str(&args[1], label, "a Str path", line)?;
                let ta = self.fresh("pa");
                let tb = self.fresh("pb");
                (
                    format!(
                        "({{ const char* {ta} = {a}; const char* {tb} = {b}; {helper}({ta}, {tb}); (void)0; }})"
                    ),
                    CType::Unit,
                )
            }
            "file_size" => {
                self.std_check(args, 1, "`file_size`/`patra_pariman`", line)?;
                let s = self.std_str(&args[0], "`file_size`", "a Str path", line)?;
                let tmp = self.fresh("p");
                (
                    format!("({{ const char* {tmp} = {s}; ram_file_size({tmp}); }})"),
                    CType::Int,
                )
            }
            "is_file" | "is_dir" | "path_exists" | "is_ascii" => {
                let (label, helper) = match canon {
                    "is_file" => ("`is_file`/`patra_pariksha`", "ram_is_file"),
                    "is_dir" => ("`is_dir`/`koshtha_pariksha`", "ram_is_dir"),
                    "path_exists" => ("`path_exists`/`marg_asti`", "ram_path_exists"),
                    _ => ("`is_ascii`/`ascii_pariksha`", "ram_ascii"),
                };
                self.std_check(args, 1, label, line)?;
                let s = self.std_str(&args[0], label, "a Str", line)?;
                let tmp = self.fresh("p");
                (
                    format!("({{ const char* {tmp} = {s}; {helper}({tmp}); }})"),
                    CType::Bool,
                )
            }
            "cwd" => {
                self.std_check(args, 0, "`cwd`/`vartaman_marg`", line)?;
                ("ram_cwd()".to_string(), CType::Str)
            }
            "run_command" | "command_output" => {
                let (label, helper) = if canon == "run_command" {
                    ("`run_command`/`adesh_chalay`", "ram_run_command")
                } else {
                    ("`command_output`/`adesh_phala`", "ram_command_output")
                };
                self.std_check(args, 2, label, line)?;
                let prog = self.std_str(&args[0], label, "a Str program name", line)?;
                let cargs = self.std_str_arr(&args[1], label, line)?;
                let tp = self.fresh("prog");
                let ta = self.fresh("args");
                let ty = if canon == "run_command" {
                    CType::Int
                } else {
                    CType::Str
                };
                (
                    format!(
                        "({{ const char* {tp} = {prog}; RamArr* {ta} = {cargs}; {helper}({tp}, {ta}); }})"
                    ),
                    ty,
                )
            }
            "set_env" | "unset_env" => {
                let is_set = canon == "set_env";
                let label = if is_set {
                    "`set_env`/`paryavarana_sthapay`"
                } else {
                    "`unset_env`/`paryavarana_apanay`"
                };
                if is_set {
                    self.std_check(args, 2, label, line)?;
                    let name = self.std_str(&args[0], label, "a Str name", line)?;
                    let value = self.std_str(&args[1], label, "a Str value", line)?;
                    let tn = self.fresh("name");
                    let tv = self.fresh("val");
                    (
                        format!(
                            "({{ const char* {tn} = {name}; const char* {tv} = {value}; ram_set_env({tn}, {tv}); (void)0; }})"
                        ),
                        CType::Unit,
                    )
                } else {
                    self.std_check(args, 1, label, line)?;
                    let name = self.std_str(&args[0], label, "a Str name", line)?;
                    let tn = self.fresh("name");
                    (
                        format!("({{ const char* {tn} = {name}; ram_unset_env({tn}); (void)0; }})"),
                        CType::Unit,
                    )
                }
            }
            "now_secs" => {
                self.std_check(args, 0, "`now_secs`/`vartaman_kshan`", line)?;
                ("ram_now_secs()".to_string(), CType::Int)
            }
            "now_ms" => {
                self.std_check(args, 0, "`now_ms`/`vartaman_kshan_sukshma`", line)?;
                ("ram_now_ms()".to_string(), CType::Int)
            }
            "sleep_ms" => {
                self.std_check(args, 1, "`sleep_ms`/`kshan_vilamb`", line)?;
                let ms = self.std_int(&args[0], "`sleep_ms`", "an Int", line)?;
                let t = self.fresh("ms");
                (
                    format!("({{ int64_t {t} = {ms}; ram_sleep_ms({t}); (void)0; }})"),
                    CType::Unit,
                )
            }
            "format_utc" => {
                self.std_check(args, 1, "`format_utc`/`utc_lekha`", line)?;
                let secs = self.std_int(&args[0], "`format_utc`", "an Int", line)?;
                let t = self.fresh("secs");
                (
                    format!("({{ int64_t {t} = {secs}; ram_format_utc({t}); }})"),
                    CType::Str,
                )
            }
            "parse_utc" => {
                self.std_check(args, 1, "`parse_utc`/`utc_patha`", line)?;
                let s = self.std_str(&args[0], "`parse_utc`", "a Str", line)?;
                let et = self.builtin_enum_ct("Option", &[CType::Int]);
                let etn = et.c_name();
                let stmp = self.fresh("utc");
                let vtmp = self.fresh("sec");
                let otmp = self.fresh("opt");
                (
                    format!(
                        "({{ const char* {stmp} = {s}; int64_t {vtmp} = 0; {etn} {otmp} = {{0}}; if (ram_parse_utc({stmp}, &{vtmp})) {{ {otmp}.tag = 0; {otmp}.p0 = {}; }} else {{ {otmp}.tag = 1; }} {otmp}; }})",
                        store_u64(CType::Int, &vtmp)
                    ),
                    et,
                )
            }
            "lines" => {
                self.std_check(args, 1, "`lines`/`pankti_vibhaj`", line)?;
                let s = self.std_str(&args[0], "`lines`", "a Str", line)?;
                let t = self.fresh("text");
                (
                    format!("({{ const char* {t} = {s}; ram_lines({t}); }})"),
                    CType::ArrStr,
                )
            }
            "pad_start" | "pad_end" => {
                let is_start = canon == "pad_start";
                let label = if is_start {
                    "`pad_start`/`adi_purnay`"
                } else {
                    "`pad_end`/`anta_purnay`"
                };
                self.std_check(args, 3, label, line)?;
                let s = self.std_str(&args[0], label, "a Str", line)?;
                let width = self.std_int(&args[1], label, "an Int width", line)?;
                let fill = self.std_str(&args[2], label, "a Str fill", line)?;
                let ts = self.fresh("s");
                let tw = self.fresh("w");
                let tf = self.fresh("f");
                (
                    format!(
                        "({{ const char* {ts} = {s}; int64_t {tw} = {width}; const char* {tf} = {fill}; ram_pad({ts}, {tw}, {tf}, {}); }})",
                        if is_start { 1 } else { 0 }
                    ),
                    CType::Str,
                )
            }
            "sha256" => {
                self.std_check(args, 1, "`sha256`/`sara_lekha`", line)?;
                let s = self.std_str(&args[0], "`sha256`", "a Str", line)?;
                let t = self.fresh("s");
                (
                    format!("({{ const char* {t} = {s}; ram_sha256_hex({t}); }})"),
                    CType::Str,
                )
            }
            "hmac_sha256" => {
                self.std_check(args, 2, "`hmac_sha256`/`sara_lekha_kunjika`", line)?;
                let key = self.std_str(&args[0], "`hmac_sha256`", "a Str key", line)?;
                let msg = self.std_str(&args[1], "`hmac_sha256`", "a Str message", line)?;
                let tk = self.fresh("key");
                let tm = self.fresh("msg");
                (
                    format!(
                        "({{ const char* {tk} = {key}; const char* {tm} = {msg}; ram_hmac_sha256_hex({tk}, {tm}); }})"
                    ),
                    CType::Str,
                )
            }
            "random_bytes" => {
                self.std_check(args, 1, "`random_bytes`/`yadricchha_ank`", line)?;
                let n = self.std_int(&args[0], "`random_bytes`", "an Int count", line)?;
                let t = self.fresh("n");
                (
                    format!("({{ int64_t {t} = {n}; ram_random_bytes({t}); }})"),
                    CType::ArrInt,
                )
            }
            "constant_time_eq" => {
                self.std_check(args, 2, "`constant_time_eq`/`samay_samata_pariksha`", line)?;
                let a = self.std_str(&args[0], "`constant_time_eq`", "a Str", line)?;
                let b = self.std_str(&args[1], "`constant_time_eq`", "a Str", line)?;
                let ta = self.fresh("a");
                let tb = self.fresh("b");
                (
                    format!(
                        "({{ const char* {ta} = {a}; const char* {tb} = {b}; ram_constant_time_eq({ta}, {tb}); }})"
                    ),
                    CType::Bool,
                )
            }
            "tcp_connect" => {
                let label = "`tcp_connect`/`tcp_yojay`";
                self.std_check(args, 3, label, line)?;
                let host = self.std_str(&args[0], label, "a Str host", line)?;
                let port = self.std_int(&args[1], label, "an Int port", line)?;
                let timeout = self.std_int(&args[2], label, "an Int timeout", line)?;
                let th = self.fresh("host");
                let tp = self.fresh("port");
                let tt = self.fresh("to");
                let oh = self.fresh("fd");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::Int, &ok, &oh, &oe);
                (
                    format!(
                        "({{ const char* {th} = {host}; int64_t {tp} = {port}; int64_t {tt} = {timeout}; int64_t {oh} = 0; const char* {oe} = 0; bool {ok} = ram_tcp_connect({th}, {tp}, {tt}, &{oh}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "tcp_listen" => {
                let label = "`tcp_listen`/`tcp_pratiksha`";
                self.std_check(args, 2, label, line)?;
                let host = self.std_str(&args[0], label, "a Str host", line)?;
                let port = self.std_int(&args[1], label, "an Int port", line)?;
                let th = self.fresh("host");
                let tp = self.fresh("port");
                let oh = self.fresh("fd");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::Int, &ok, &oh, &oe);
                (
                    format!(
                        "({{ const char* {th} = {host}; int64_t {tp} = {port}; int64_t {oh} = 0; const char* {oe} = 0; bool {ok} = ram_tcp_listen({th}, {tp}, &{oh}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "tcp_accept" => {
                let label = "`tcp_accept`/`tcp_svikar`";
                self.std_check(args, 2, label, line)?;
                let h = self.std_int(&args[0], label, "an Int listener handle", line)?;
                let timeout = self.std_int(&args[1], label, "an Int timeout", line)?;
                let th = self.fresh("h");
                let tt = self.fresh("to");
                let oh = self.fresh("fd");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::Int, &ok, &oh, &oe);
                (
                    format!(
                        "({{ int64_t {th} = {h}; int64_t {tt} = {timeout}; int64_t {oh} = 0; const char* {oe} = 0; bool {ok} = ram_tcp_accept({th}, {tt}, &{oh}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "tcp_read" => {
                let label = "`tcp_read`/`tcp_patha`";
                self.std_check(args, 3, label, line)?;
                let h = self.std_int(&args[0], label, "an Int socket handle", line)?;
                let max = self.std_int(&args[1], label, "an Int max_bytes", line)?;
                let timeout = self.std_int(&args[2], label, "an Int timeout", line)?;
                let th = self.fresh("h");
                let tm = self.fresh("max");
                let tt = self.fresh("to");
                let ot = self.fresh("text");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::Str, &ok, &ot, &oe);
                (
                    format!(
                        "({{ int64_t {th} = {h}; int64_t {tm} = {max}; int64_t {tt} = {timeout}; const char* {ot} = 0; const char* {oe} = 0; bool {ok} = ram_tcp_read_text({th}, {tm}, {tt}, &{ot}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "tcp_read_bytes" => {
                let label = "`tcp_read_bytes`/`tcp_ank_patha`";
                self.std_check(args, 3, label, line)?;
                let h = self.std_int(&args[0], label, "an Int socket handle", line)?;
                let max = self.std_int(&args[1], label, "an Int max_bytes", line)?;
                let timeout = self.std_int(&args[2], label, "an Int timeout", line)?;
                let th = self.fresh("h");
                let tm = self.fresh("max");
                let tt = self.fresh("to");
                let oa = self.fresh("bytes");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::ArrInt, &ok, &oa, &oe);
                (
                    format!(
                        "({{ int64_t {th} = {h}; int64_t {tm} = {max}; int64_t {tt} = {timeout}; RamArr* {oa} = 0; const char* {oe} = 0; bool {ok} = ram_tcp_read_bytes({th}, {tm}, {tt}, &{oa}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "tcp_read_until" => {
                let label = "`tcp_read_until`/`tcp_sima_patha`";
                self.std_check(args, 4, label, line)?;
                let h = self.std_int(&args[0], label, "an Int socket handle", line)?;
                let delim = self.std_str(&args[1], label, "a Str delimiter", line)?;
                let max = self.std_int(&args[2], label, "an Int max_bytes", line)?;
                let timeout = self.std_int(&args[3], label, "an Int timeout", line)?;
                let th = self.fresh("h");
                let td = self.fresh("delim");
                let tm = self.fresh("max");
                let tt = self.fresh("to");
                let ot = self.fresh("text");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::Str, &ok, &ot, &oe);
                (
                    format!(
                        "({{ int64_t {th} = {h}; const char* {td} = {delim}; int64_t {tm} = {max}; int64_t {tt} = {timeout}; const char* {ot} = 0; const char* {oe} = 0; bool {ok} = ram_tcp_read_until({th}, {td}, {tm}, {tt}, &{ot}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "tcp_read_exact" => {
                let label = "`tcp_read_exact`/`tcp_nishchit_patha`";
                self.std_check(args, 3, label, line)?;
                let h = self.std_int(&args[0], label, "an Int socket handle", line)?;
                let count = self.std_int(&args[1], label, "an Int byte count", line)?;
                let timeout = self.std_int(&args[2], label, "an Int timeout", line)?;
                let th = self.fresh("h");
                let tc = self.fresh("count");
                let tt = self.fresh("to");
                let oa = self.fresh("bytes");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::ArrInt, &ok, &oa, &oe);
                (
                    format!(
                        "({{ int64_t {th} = {h}; int64_t {tc} = {count}; int64_t {tt} = {timeout}; RamArr* {oa} = 0; const char* {oe} = 0; bool {ok} = ram_tcp_read_exact({th}, {tc}, {tt}, &{oa}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "tcp_write" => {
                let label = "`tcp_write`/`tcp_lekha`";
                self.std_check(args, 3, label, line)?;
                let h = self.std_int(&args[0], label, "an Int socket handle", line)?;
                let text = self.std_str(&args[1], label, "a Str", line)?;
                let timeout = self.std_int(&args[2], label, "an Int timeout", line)?;
                let th = self.fresh("h");
                let tx = self.fresh("text");
                let tt = self.fresh("to");
                let ow = self.fresh("written");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::Int, &ok, &ow, &oe);
                (
                    format!(
                        "({{ int64_t {th} = {h}; const char* {tx} = {text}; int64_t {tt} = {timeout}; int64_t {ow} = 0; const char* {oe} = 0; bool {ok} = ram_tcp_write_text({th}, {tx}, {tt}, &{ow}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "tcp_write_bytes" => {
                let label = "`tcp_write_bytes`/`tcp_ank_lekha`";
                self.std_check(args, 3, label, line)?;
                let h = self.std_int(&args[0], label, "an Int socket handle", line)?;
                let bytes = self.std_int_arr(&args[1], label, line)?;
                let timeout = self.std_int(&args[2], label, "an Int timeout", line)?;
                let th = self.fresh("h");
                let tb = self.fresh("bytes");
                let tt = self.fresh("to");
                let ow = self.fresh("written");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::Int, &ok, &ow, &oe);
                (
                    format!(
                        "({{ int64_t {th} = {h}; RamArr* {tb} = {bytes}; int64_t {tt} = {timeout}; int64_t {ow} = 0; const char* {oe} = 0; bool {ok} = ram_tcp_write_bytes({th}, {tb}, {tt}, &{ow}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "tcp_shutdown" => {
                let label = "`tcp_shutdown`/`tcp_ardh_bandh`";
                self.std_check(args, 2, label, line)?;
                let h = self.std_int(&args[0], label, "an Int socket handle", line)?;
                let how = self.std_str(&args[1], label, "a Str direction", line)?;
                let th = self.fresh("h");
                let thw = self.fresh("how");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::Bool, &ok, "true", &oe);
                (
                    format!(
                        "({{ int64_t {th} = {h}; const char* {thw} = {how}; const char* {oe} = 0; bool {ok} = ram_tcp_shutdown_stream({th}, {thw}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "tcp_close" | "udp_close" => {
                let label = if canon == "tcp_close" {
                    "`tcp_close`/`tcp_bandh`"
                } else {
                    "`udp_close`/`udp_bandh`"
                };
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int socket handle", line)?;
                let th = self.fresh("h");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::Bool, &ok, "true", &oe);
                (
                    format!(
                        "({{ int64_t {th} = {h}; const char* {oe} = 0; bool {ok} = ram_socket_close_handle({th}, \"{canon}\", &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "tcp_local_port" => {
                let label = "`tcp_local_port`/`tcp_sthaniya_dvar`";
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int socket handle", line)?;
                let th = self.fresh("h");
                let op = self.fresh("port");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::Int, &ok, &op, &oe);
                (
                    format!(
                        "({{ int64_t {th} = {h}; int64_t {op} = 0; const char* {oe} = 0; bool {ok} = ram_tcp_local_port_value({th}, \"tcp_local_port\", &{op}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "tcp_local_addr" | "tcp_peer_addr" => {
                let (label, helper, opname) = if canon == "tcp_local_addr" {
                    (
                        "`tcp_local_addr`/`tcp_sva_pata`",
                        "ram_tcp_local_addr_text",
                        "tcp_local_addr",
                    )
                } else {
                    (
                        "`tcp_peer_addr`/`tcp_para_pata`",
                        "ram_tcp_peer_addr_text",
                        "tcp_peer_addr",
                    )
                };
                self.std_check(args, 1, label, line)?;
                let h = self.std_int(&args[0], label, "an Int socket handle", line)?;
                let th = self.fresh("h");
                let oa = self.fresh("addr");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::Str, &ok, &oa, &oe);
                (
                    format!(
                        "({{ int64_t {th} = {h}; const char* {oa} = 0; const char* {oe} = 0; bool {ok} = {helper}({th}, \"{opname}\", &{oa}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "udp_bind" => {
                let label = "`udp_bind`/`udp_sthapay`";
                self.std_check(args, 2, label, line)?;
                let host = self.std_str(&args[0], label, "a Str host", line)?;
                let port = self.std_int(&args[1], label, "an Int port", line)?;
                let th = self.fresh("host");
                let tp = self.fresh("port");
                let oh = self.fresh("fd");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::Int, &ok, &oh, &oe);
                (
                    format!(
                        "({{ const char* {th} = {host}; int64_t {tp} = {port}; int64_t {oh} = 0; const char* {oe} = 0; bool {ok} = ram_udp_bind_socket({th}, {tp}, &{oh}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "udp_send_to" => {
                let label = "`udp_send_to`/`udp_preshay`";
                self.std_check(args, 5, label, line)?;
                let h = self.std_int(&args[0], label, "an Int socket handle", line)?;
                let host = self.std_str(&args[1], label, "a Str host", line)?;
                let port = self.std_int(&args[2], label, "an Int port", line)?;
                let text = self.std_str(&args[3], label, "a Str payload", line)?;
                let timeout = self.std_int(&args[4], label, "an Int timeout", line)?;
                let th = self.fresh("h");
                let thost = self.fresh("host");
                let tp = self.fresh("port");
                let tx = self.fresh("text");
                let tt = self.fresh("to");
                let ow = self.fresh("written");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let (res, ty) = self.std_result_expr(CType::Int, &ok, &ow, &oe);
                (
                    format!(
                        "({{ int64_t {th} = {h}; const char* {thost} = {host}; int64_t {tp} = {port}; const char* {tx} = {text}; int64_t {tt} = {timeout}; int64_t {ow} = 0; const char* {oe} = 0; bool {ok} = ram_udp_send_datagram({th}, {thost}, {tp}, {tx}, {tt}, &{ow}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            "udp_recv_from" => {
                let label = "`udp_recv_from`/`udp_praap`";
                self.std_check(args, 3, label, line)?;
                let h = self.std_int(&args[0], label, "an Int socket handle", line)?;
                let max = self.std_int(&args[1], label, "an Int max_bytes", line)?;
                let timeout = self.std_int(&args[2], label, "an Int timeout", line)?;
                let th = self.fresh("h");
                let tm = self.fresh("max");
                let tt = self.fresh("to");
                let ot = self.fresh("tuple");
                let oe = self.fresh("err");
                let ok = self.fresh("ok");
                let tuple_ct = CType::Tuple(Box::leak(
                    vec![CType::Str, CType::Str, CType::Int].into_boxed_slice(),
                ));
                let (res, ty) = self.std_result_expr(tuple_ct, &ok, &ot, &oe);
                (
                    format!(
                        "({{ int64_t {th} = {h}; int64_t {tm} = {max}; int64_t {tt} = {timeout}; RamTuple* {ot} = 0; const char* {oe} = 0; bool {ok} = ram_udp_recv_datagram({th}, {tm}, {tt}, &{ot}, &{oe}); {res}; }})"
                    ),
                    ty,
                )
            }
            _ => return Ok(None),
        };
        Ok(Some(result))
    }
}
