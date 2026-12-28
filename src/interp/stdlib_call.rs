//! Interpreter bridge for the 0.41 system/data standard-library builtins.

use super::*;
use crate::concurrency::{self, ChanRecv};
use crate::{gui, netlib, stdlib, term};

fn check_args(args: &[Value], n: usize, label: &str, line: usize) -> Result<(), EvalErr> {
    if args.len() != n {
        return err(format!(
            "{}: {} expects {} argument(s), got {}",
            line,
            label,
            n,
            args.len()
        ));
    }
    Ok(())
}

fn want_str<'a>(v: &'a Value, label: &str, what: &str, line: usize) -> Result<&'a str, EvalErr> {
    match v {
        Value::Str(s) => Ok(s),
        other => err(format!(
            "{}: {} expects {}, found {}",
            line,
            label,
            what,
            other.ty_name()
        )),
    }
}

fn want_int(v: &Value, label: &str, what: &str, line: usize) -> Result<i64, EvalErr> {
    match v {
        Value::Int(i) => Ok(*i),
        other => err(format!(
            "{}: {} expects {}, found {}",
            line,
            label,
            what,
            other.ty_name()
        )),
    }
}

fn want_int_arr(v: &Value, label: &str, line: usize) -> Result<Vec<i64>, EvalErr> {
    let arr = match v {
        Value::Array(a) => a,
        other => {
            return err(format!(
                "{}: {} expects an [Int] array, found {}",
                line,
                label,
                other.ty_name()
            ))
        }
    };
    let b = arr.borrow();
    if b.elem != Type::Int {
        return err(format!(
            "{}: {} expects an Int array, found [{}]",
            line,
            label,
            type_name(&b.elem)
        ));
    }
    b.items
        .iter()
        .enumerate()
        .map(|(i, item)| match item {
            Value::Int(x) => Ok(*x),
            other => err(format!(
                "{}: {} expects an Int array, found {} at index {}",
                line,
                label,
                other.ty_name(),
                i
            )),
        })
        .collect()
}

fn want_str_arr(v: &Value, label: &str, line: usize) -> Result<Vec<String>, EvalErr> {
    let arr = match v {
        Value::Array(a) => a,
        other => {
            return err(format!(
                "{}: {} expects a [Str] array, found {}",
                line,
                label,
                other.ty_name()
            ))
        }
    };
    let b = arr.borrow();
    if b.elem != Type::Str {
        return err(format!(
            "{}: {} expects a Str array, found [{}]",
            line,
            label,
            type_name(&b.elem)
        ));
    }
    b.items
        .iter()
        .enumerate()
        .map(|(i, item)| match item {
            Value::Str(s) => Ok(s.clone()),
            other => err(format!(
                "{}: {} expects a Str array, found {} at index {}",
                line,
                label,
                other.ty_name(),
                i
            )),
        })
        .collect()
}

fn int_array(items: Vec<i64>) -> Value {
    Value::Array(Rc::new(RefCell::new(ArrVal {
        elem: Type::Int,
        items: items.into_iter().map(Value::Int).collect(),
    })))
}

fn str_array(items: Vec<String>) -> Value {
    Value::Array(Rc::new(RefCell::new(ArrVal {
        elem: Type::Str,
        items: items.into_iter().map(Value::Str).collect(),
    })))
}

fn some(inner: Type, value: Value) -> Value {
    Value::Enum(EnumVal {
        name: "Option".to_string(),
        type_args: vec![inner],
        variant: "Some".to_string(),
        fields: vec![value],
    })
}

fn none(inner: Type) -> Value {
    Value::Enum(EnumVal {
        name: "Option".to_string(),
        type_args: vec![inner],
        variant: "None".to_string(),
        fields: Vec::new(),
    })
}

fn result_ok(ok: Type, value: Value) -> Value {
    Value::Enum(EnumVal {
        name: "Result".to_string(),
        type_args: vec![ok, Type::Str],
        variant: "Ok".to_string(),
        fields: vec![value],
    })
}

fn result_err(ok: Type, msg: String) -> Value {
    Value::Enum(EnumVal {
        name: "Result".to_string(),
        type_args: vec![ok, Type::Str],
        variant: "Err".to_string(),
        fields: vec![Value::Str(msg)],
    })
}

pub(crate) fn call_stdlib(
    canon: &str,
    args: &[Value],
    line: usize,
) -> Result<Option<Value>, EvalErr> {
    let out = match canon {
        "term_is_tty" => {
            let label = "`term_is_tty`/`tty_asti`";
            check_args(args, 0, label, line)?;
            Value::Bool(term::is_tty())
        }
        "term_enter_raw" => {
            let label = "`term_enter_raw`/`tty_raw_pravesh`";
            check_args(args, 0, label, line)?;
            let ok = term::enter_raw()
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Bool(ok)
        }
        "term_leave_raw" => {
            let label = "`term_leave_raw`/`tty_raw_nirgam`";
            check_args(args, 0, label, line)?;
            term::leave_raw().map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Unit
        }
        "term_size" => {
            let label = "`term_size`/`tty_maap`";
            check_args(args, 0, label, line)?;
            let (cols, rows) = term::size();
            Value::Tuple(vec![Value::Int(cols), Value::Int(rows)])
        }
        "term_read_byte" => {
            let label = "`term_read_byte`/`tty_ank_path`";
            check_args(args, 1, label, line)?;
            let timeout = want_int(&args[0], label, "an Int timeout in ms", line)?;
            match term::read_byte(timeout)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?
            {
                Some(b) => some(Type::Int, Value::Int(b)),
                None => none(Type::Int),
            }
        }
        "term_write" => {
            let label = "`term_write`/`tty_lekha`";
            check_args(args, 1, label, line)?;
            let s = want_str(&args[0], label, "a Str", line)?;
            term::write(s).map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Unit
        }
        "gui_platform" => {
            let label = "`gui_platform`/`gui_manch`";
            check_args(args, 0, label, line)?;
            Value::Str(gui::platform())
        }
        "gui_window_create" => {
            let label = "`gui_window_create`/`gui_gavaksha_rachna`";
            check_args(args, 3, label, line)?;
            let title = want_str(&args[0], label, "a Str title", line)?;
            let width = want_int(&args[1], label, "an Int width", line)?;
            let height = want_int(&args[2], label, "an Int height", line)?;
            match gui::window_create(title, width, height) {
                Ok(id) => result_ok(Type::Int, Value::Int(id)),
                Err(e) => result_err(Type::Int, e),
            }
        }
        "gui_window_destroy" => {
            let label = "`gui_window_destroy`/`gui_gavaksha_nash`";
            check_args(args, 1, label, line)?;
            let id = want_int(&args[0], label, "an Int window handle", line)?;
            gui::window_destroy(id);
            Value::Unit
        }
        "gui_window_set_title" => {
            let label = "`gui_window_set_title`/`gui_gavaksha_shirshak`";
            check_args(args, 2, label, line)?;
            let id = want_int(&args[0], label, "an Int window handle", line)?;
            let title = want_str(&args[1], label, "a Str title", line)?;
            Value::Bool(gui::window_set_title(id, title))
        }
        "gui_window_resize" => {
            let label = "`gui_window_resize`/`gui_gavaksha_maap_parivart`";
            check_args(args, 3, label, line)?;
            let id = want_int(&args[0], label, "an Int window handle", line)?;
            let width = want_int(&args[1], label, "an Int width", line)?;
            let height = want_int(&args[2], label, "an Int height", line)?;
            match gui::window_resize(id, width, height) {
                Ok(()) => result_ok(Type::Bool, Value::Bool(true)),
                Err(e) => result_err(Type::Bool, e),
            }
        }
        "gui_window_size" => {
            let label = "`gui_window_size`/`gui_gavaksha_maap`";
            check_args(args, 1, label, line)?;
            let id = want_int(&args[0], label, "an Int window handle", line)?;
            let (w, h) = gui::window_size(id);
            Value::Tuple(vec![Value::Int(w), Value::Int(h)])
        }
        "gui_window_scale" => {
            let label = "`gui_window_scale`/`gui_gavaksha_gunak`";
            check_args(args, 1, label, line)?;
            let id = want_int(&args[0], label, "an Int window handle", line)?;
            Value::Float(gui::window_scale(id))
        }
        "gui_present" => {
            let label = "`gui_present`/`gui_chitra_pradarsh`";
            check_args(args, 2, label, line)?;
            let id = want_int(&args[0], label, "an Int window handle", line)?;
            let pixels = want_int_arr(&args[1], label, line)?;
            match gui::present(id, &pixels) {
                Ok(()) => result_ok(Type::Bool, Value::Bool(true)),
                Err(e) => result_err(Type::Bool, e),
            }
        }
        "gui_request_redraw" => {
            let label = "`gui_request_redraw`/`gui_punar_lekhan`";
            check_args(args, 1, label, line)?;
            let id = want_int(&args[0], label, "an Int window handle", line)?;
            Value::Bool(gui::request_redraw(id))
        }
        "gui_poll_event" => {
            let label = "`gui_poll_event`/`gui_ghatana_grah`";
            check_args(args, 2, label, line)?;
            let id = want_int(&args[0], label, "an Int window handle", line)?;
            let timeout = want_int(&args[1], label, "an Int timeout in ms", line)?;
            let (k, a, b, c, d) = gui::poll_event(id, timeout);
            Value::Tuple(vec![
                Value::Int(k),
                Value::Int(a),
                Value::Int(b),
                Value::Int(c),
                Value::Int(d),
            ])
        }
        "gui_clipboard_get" => {
            let label = "`gui_clipboard_get`/`gui_phalak_path`";
            check_args(args, 1, label, line)?;
            let id = want_int(&args[0], label, "an Int window handle", line)?;
            Value::Str(gui::clipboard_get(id))
        }
        "gui_clipboard_set" => {
            let label = "`gui_clipboard_set`/`gui_phalak_lekha`";
            check_args(args, 2, label, line)?;
            let id = want_int(&args[0], label, "an Int window handle", line)?;
            let text = want_str(&args[1], label, "a Str", line)?;
            Value::Bool(gui::clipboard_set(id, text))
        }
        "gui_inject_event" => {
            let label = "`gui_inject_event`/`gui_ghatana_khip`";
            check_args(args, 6, label, line)?;
            let id = want_int(&args[0], label, "an Int window handle", line)?;
            let kind = want_int(&args[1], label, "an Int event kind", line)?;
            let a = want_int(&args[2], label, "an Int payload", line)?;
            let b = want_int(&args[3], label, "an Int payload", line)?;
            let c = want_int(&args[4], label, "an Int payload", line)?;
            let d = want_int(&args[5], label, "an Int payload", line)?;
            Value::Bool(gui::inject_event(id, kind, a, b, c, d))
        }
        "thread_join" => {
            let label = "`thread_join`/`sutra_milan`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int thread handle", line)?;
            let value = concurrency::thread_join(h)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Int(value)
        }
        "task_cancel" => {
            let label = "`task_cancel`/`karya_nirodh`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int task handle", line)?;
            concurrency::task_cancel(h)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Bool(true)
        }
        "task_is_cancelled" => {
            let label = "`task_is_cancelled`/`karya_nirodhit`";
            check_args(args, 0, label, line)?;
            Value::Bool(concurrency::task_is_cancelled())
        }
        "task_await_timeout" => {
            let label = "`task_await_timeout`/`karya_pratiksha_avadhi`";
            check_args(args, 2, label, line)?;
            let h = want_int(&args[0], label, "an Int task handle", line)?;
            let timeout = want_int(&args[1], label, "an Int timeout in ms", line)?;
            match concurrency::task_await_timeout(h, timeout)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?
            {
                Some(v) => some(Type::Int, Value::Int(v)),
                None => none(Type::Int),
            }
        }
        "task_try_await" => {
            let label = "`task_try_await`/`karya_prayatna_pratiksha`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int task handle", line)?;
            match concurrency::task_try_await(h)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?
            {
                Some(v) => some(Type::Int, Value::Int(v)),
                None => none(Type::Int),
            }
        }
        "channel_new" => {
            let label = "`channel_new`/`vahini_nava`";
            check_args(args, 1, label, line)?;
            let cap = want_int(&args[0], label, "an Int capacity", line)?;
            let h = concurrency::channel_new(cap)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Int(h)
        }
        "channel_send" => {
            let label = "`channel_send`/`vahini_presh`";
            check_args(args, 2, label, line)?;
            let h = want_int(&args[0], label, "an Int channel handle", line)?;
            let v = want_int(&args[1], label, "an Int payload", line)?;
            concurrency::channel_send(h, v)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Unit
        }
        "channel_try_send" => {
            let label = "`channel_try_send`/`vahini_prayatna_presh`";
            check_args(args, 2, label, line)?;
            let h = want_int(&args[0], label, "an Int channel handle", line)?;
            let v = want_int(&args[1], label, "an Int payload", line)?;
            let ok = concurrency::channel_try_send(h, v)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Bool(ok)
        }
        "channel_recv" => {
            let label = "`channel_recv`/`vahini_grah`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int channel handle", line)?;
            match concurrency::channel_recv(h)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?
            {
                ChanRecv::Value(v) => some(Type::Int, Value::Int(v)),
                ChanRecv::Closed => none(Type::Int),
            }
        }
        "channel_try_recv" => {
            let label = "`channel_try_recv`/`vahini_prayatna_grah`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int channel handle", line)?;
            match concurrency::channel_try_recv(h)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?
            {
                Some(v) => some(Type::Int, Value::Int(v)),
                None => none(Type::Int),
            }
        }
        "channel_close" => {
            let label = "`channel_close`/`vahini_bandh`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int channel handle", line)?;
            concurrency::channel_close(h)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Unit
        }
        "channel_is_closed" => {
            let label = "`channel_is_closed`/`vahini_baddha`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int channel handle", line)?;
            let closed = concurrency::channel_is_closed(h)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Bool(closed)
        }
        "mutex_new" => {
            let label = "`mutex_new`/`argala_nava`";
            check_args(args, 0, label, line)?;
            Value::Int(concurrency::mutex_new())
        }
        "mutex_lock" => {
            let label = "`mutex_lock`/`argala_grah`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int mutex handle", line)?;
            concurrency::mutex_lock(h)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Unit
        }
        "mutex_try_lock" => {
            let label = "`mutex_try_lock`/`argala_prayatna_grah`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int mutex handle", line)?;
            let ok = concurrency::mutex_try_lock(h)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Bool(ok)
        }
        "mutex_unlock" => {
            let label = "`mutex_unlock`/`argala_mukt`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int mutex handle", line)?;
            concurrency::mutex_unlock(h)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Unit
        }
        "atomic_new" => {
            let label = "`atomic_new`/`anu_nirman`";
            check_args(args, 1, label, line)?;
            let initial = want_int(&args[0], label, "an Int initial value", line)?;
            Value::Int(concurrency::atomic_new(initial))
        }
        "atomic_load" => {
            let label = "`atomic_load`/`anu_path`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int atomic handle", line)?;
            let v = concurrency::atomic_load(h)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Int(v)
        }
        "atomic_store" => {
            let label = "`atomic_store`/`anu_sthap`";
            check_args(args, 2, label, line)?;
            let h = want_int(&args[0], label, "an Int atomic handle", line)?;
            let v = want_int(&args[1], label, "an Int value", line)?;
            concurrency::atomic_store(h, v)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Unit
        }
        "atomic_add" => {
            let label = "`atomic_add`/`anu_vardh`";
            check_args(args, 2, label, line)?;
            let h = want_int(&args[0], label, "an Int atomic handle", line)?;
            let d = want_int(&args[1], label, "an Int delta", line)?;
            let old = concurrency::atomic_add(h, d)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Int(old)
        }
        "atomic_sub" => {
            let label = "`atomic_sub`/`anu_hras`";
            check_args(args, 2, label, line)?;
            let h = want_int(&args[0], label, "an Int atomic handle", line)?;
            let d = want_int(&args[1], label, "an Int delta", line)?;
            let old = concurrency::atomic_sub(h, d)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Int(old)
        }
        "atomic_exchange" => {
            let label = "`atomic_exchange`/`anu_parivart`";
            check_args(args, 2, label, line)?;
            let h = want_int(&args[0], label, "an Int atomic handle", line)?;
            let v = want_int(&args[1], label, "an Int value", line)?;
            let old = concurrency::atomic_exchange(h, v)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Int(old)
        }
        "atomic_compare_exchange" => {
            let label = "`atomic_compare_exchange`/`anu_tulya_parivart`";
            check_args(args, 3, label, line)?;
            let h = want_int(&args[0], label, "an Int atomic handle", line)?;
            let expected = want_int(&args[1], label, "an Int expected value", line)?;
            let desired = want_int(&args[2], label, "an Int desired value", line)?;
            let ok = concurrency::atomic_compare_exchange(h, expected, desired)
                .map_err(|e| EvalErr::Error(format!("{}: {}: {}", line, label, e)))?;
            Value::Bool(ok)
        }
        "ptr_null" => {
            check_args(args, 0, "`ptr_null`/`shunya_suchak`", line)?;
            Value::RawPtr(0)
        }
        "ptr_from_int" => {
            let label = "`ptr_from_int`/`ank_suchak`";
            check_args(args, 1, label, line)?;
            let n = want_int(&args[0], label, "an Int", line)?;
            Value::RawPtr(n as usize)
        }
        "ptr_to_int" => {
            let label = "`ptr_to_int`/`suchak_ank`";
            check_args(args, 1, label, line)?;
            match &args[0] {
                Value::RawPtr(p) => Value::Int(*p as i64),
                other => {
                    return err(format!(
                        "{}: {} expects a RawPtr, found {}",
                        line,
                        label,
                        other.ty_name()
                    ))
                }
            }
        }
        "ptr_is_null" => {
            let label = "`ptr_is_null`/`suchak_shunya`";
            check_args(args, 1, label, line)?;
            match &args[0] {
                Value::RawPtr(p) => Value::Bool(*p == 0),
                other => {
                    return err(format!(
                        "{}: {} expects a RawPtr, found {}",
                        line,
                        label,
                        other.ty_name()
                    ))
                }
            }
        }
        "str_to_bytes" => {
            check_args(args, 1, "`str_to_bytes`/`akshara_ank`", line)?;
            let s = want_str(&args[0], "`str_to_bytes`", "a Str", line)?;
            int_array(stdlib::str_to_bytes(s))
        }
        "bytes_to_str" => {
            check_args(args, 1, "`bytes_to_str`/`ank_akshara`", line)?;
            let b = want_int_arr(&args[0], "`bytes_to_str`", line)?;
            let v = stdlib::bytes_to_str(&b, "`bytes_to_str`/`ank_akshara`")
                .map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
            match v {
                Some(s) => some(Type::Str, Value::Str(s)),
                None => none(Type::Str),
            }
        }
        "bytes_to_hex" => {
            check_args(args, 1, "`bytes_to_hex`/`shodashank_lekha`", line)?;
            let b = want_int_arr(&args[0], "`bytes_to_hex`", line)?;
            let s = stdlib::bytes_to_hex(&b, "`bytes_to_hex`/`shodashank_lekha`")
                .map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
            Value::Str(s)
        }
        "hex_to_bytes" => {
            check_args(args, 1, "`hex_to_bytes`/`shodashank_patha`", line)?;
            let s = want_str(&args[0], "`hex_to_bytes`", "a Str", line)?;
            match stdlib::hex_to_bytes(s) {
                Some(b) => some(Type::Array(Box::new(Type::Int)), int_array(b)),
                None => none(Type::Array(Box::new(Type::Int))),
            }
        }
        "bytes_to_base64" => {
            check_args(args, 1, "`bytes_to_base64`/`chatusashtyank_lekha`", line)?;
            let b = want_int_arr(&args[0], "`bytes_to_base64`", line)?;
            let s = stdlib::bytes_to_base64(&b, "`bytes_to_base64`/`chatusashtyank_lekha`")
                .map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
            Value::Str(s)
        }
        "base64_to_bytes" => {
            check_args(args, 1, "`base64_to_bytes`/`chatusashtyank_patha`", line)?;
            let s = want_str(&args[0], "`base64_to_bytes`", "a Str", line)?;
            match stdlib::base64_to_bytes(s) {
                Some(b) => some(Type::Array(Box::new(Type::Int)), int_array(b)),
                None => none(Type::Array(Box::new(Type::Int))),
            }
        }
        "utf8_valid" => {
            check_args(args, 1, "`utf8_valid`/`utf8_pariksha`", line)?;
            let s = want_str(&args[0], "`utf8_valid`", "a Str", line)?;
            Value::Bool(stdlib::utf8_valid(s))
        }
        "chars" => {
            check_args(args, 1, "`chars`/`varna_suchi`", line)?;
            let s = want_str(&args[0], "`chars`/`varna_suchi`", "a Str", line)?;
            str_array(stdlib::string_chars(s))
        }
        "char_len" => {
            check_args(args, 1, "`char_len`/`varna_sankhya`", line)?;
            let s = want_str(&args[0], "`char_len`/`varna_sankhya`", "a Str", line)?;
            Value::Int(s.chars().count() as i64)
        }
        "byte_len" => {
            check_args(args, 1, "`byte_len`/`akshara_ank_maap`", line)?;
            let s = want_str(&args[0], "`byte_len`/`akshara_ank_maap`", "a Str", line)?;
            Value::Int(s.len() as i64)
        }
        "substr" => {
            check_args(args, 3, "`substr`/`vakya_ansha`", line)?;
            let s = want_str(&args[0], "`substr`/`vakya_ansha`", "a Str", line)?;
            let start = want_int(&args[1], "`substr`/`vakya_ansha`", "an Int start", line)?;
            let length = want_int(&args[2], "`substr`/`vakya_ansha`", "an Int length", line)?;
            let out = stdlib::substr_codepoints(s, start, length)
                .map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
            Value::Str(out)
        }
        "path_join" | "path_basename" | "path_dirname" | "path_extension" | "path_normalize" => {
            let label = match canon {
                "path_join" => "`path_join`/`marg_yojay`",
                "path_basename" => "`path_basename`/`marg_anta_nama`",
                "path_dirname" => "`path_dirname`/`marg_adi`",
                "path_extension" => "`path_extension`/`marg_uttara`",
                _ => "`path_normalize`/`marg_shodhay`",
            };
            let total = if canon == "path_join" { 2 } else { 1 };
            check_args(args, total, label, line)?;
            let a = want_str(&args[0], label, "a Str path", line)?;
            let s = match canon {
                "path_join" => {
                    let b = want_str(&args[1], label, "a Str path", line)?;
                    stdlib::path_join(a, b)
                }
                "path_basename" => stdlib::path_basename(a),
                "path_dirname" => stdlib::path_dirname(a),
                "path_extension" => stdlib::path_extension(a),
                _ => stdlib::path_normalize(a),
            };
            Value::Str(s)
        }
        "list_dir" => {
            check_args(args, 1, "`list_dir`/`koshtha_suchi`", line)?;
            let p = want_str(&args[0], "`list_dir`", "a Str path", line)?;
            let names =
                stdlib::list_dir(p).map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
            str_array(names)
        }
        "make_dir" | "make_dir_all" | "remove_dir" | "remove_dir_all" | "set_cwd" => {
            let label = match canon {
                "make_dir" => "`make_dir`/`koshtha_kuru`",
                "make_dir_all" => "`make_dir_all`/`koshtha_sarvam_kuru`",
                "remove_dir" => "`remove_dir`/`koshtha_apanay`",
                "remove_dir_all" => "`remove_dir_all`/`koshtha_sarvam_apanay`",
                _ => "`set_cwd`/`vartaman_marg_sthapay`",
            };
            check_args(args, 1, label, line)?;
            let p = want_str(&args[0], label, "a Str path", line)?;
            let r = match canon {
                "make_dir" => stdlib::make_dir(p),
                "make_dir_all" => stdlib::make_dir_all(p),
                "remove_dir" => stdlib::remove_dir(p),
                "remove_dir_all" => stdlib::remove_dir_all(p),
                _ => stdlib::set_cwd(p),
            };
            r.map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
            Value::Unit
        }
        "rename_path" | "copy_file" => {
            let label = if canon == "rename_path" {
                "`rename_path`/`marg_nama_parivartay`"
            } else {
                "`copy_file`/`patra_pratilipi`"
            };
            check_args(args, 2, label, line)?;
            let a = want_str(&args[0], label, "a Str path", line)?;
            let b = want_str(&args[1], label, "a Str path", line)?;
            let r = if canon == "rename_path" {
                stdlib::rename_path(a, b)
            } else {
                stdlib::copy_file(a, b)
            };
            r.map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
            Value::Unit
        }
        "file_size" => {
            check_args(args, 1, "`file_size`/`patra_pariman`", line)?;
            let p = want_str(&args[0], "`file_size`", "a Str path", line)?;
            Value::Int(
                stdlib::file_size(p).map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?,
            )
        }
        "is_file" | "is_dir" | "path_exists" => {
            let label = match canon {
                "is_file" => "`is_file`/`patra_pariksha`",
                "is_dir" => "`is_dir`/`koshtha_pariksha`",
                _ => "`path_exists`/`marg_asti`",
            };
            check_args(args, 1, label, line)?;
            let p = want_str(&args[0], label, "a Str path", line)?;
            let b = match canon {
                "is_file" => stdlib::is_file(p),
                "is_dir" => stdlib::is_dir(p),
                _ => stdlib::path_exists(p),
            };
            Value::Bool(b)
        }
        "cwd" => {
            check_args(args, 0, "`cwd`/`vartaman_marg`", line)?;
            Value::Str(stdlib::cwd().map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?)
        }
        "run_command" | "command_output" => {
            let label = if canon == "run_command" {
                "`run_command`/`adesh_chalay`"
            } else {
                "`command_output`/`adesh_phala`"
            };
            check_args(args, 2, label, line)?;
            let prog = want_str(&args[0], label, "a Str program name", line)?;
            let cargs = want_str_arr(&args[1], label, line)?;
            if canon == "run_command" {
                let code = stdlib::run_command(prog, &cargs)
                    .map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
                Value::Int(code)
            } else {
                let text = stdlib::command_output(prog, &cargs)
                    .map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
                Value::Str(text)
            }
        }
        "set_env" | "unset_env" => {
            let label = if canon == "set_env" {
                "`set_env`/`paryavarana_sthapay`"
            } else {
                "`unset_env`/`paryavarana_apanay`"
            };
            if canon == "set_env" {
                check_args(args, 2, label, line)?;
                let name = want_str(&args[0], label, "a Str name", line)?;
                let value = want_str(&args[1], label, "a Str value", line)?;
                stdlib::set_env(name, value)
                    .map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
            } else {
                check_args(args, 1, label, line)?;
                let name = want_str(&args[0], label, "a Str name", line)?;
                stdlib::unset_env(name).map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
            }
            Value::Unit
        }
        "now_secs" => {
            check_args(args, 0, "`now_secs`/`vartaman_kshan`", line)?;
            Value::Int(stdlib::now_secs().map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?)
        }
        "now_ms" => {
            check_args(args, 0, "`now_ms`/`vartaman_kshan_sukshma`", line)?;
            Value::Int(stdlib::now_ms().map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?)
        }
        "sleep_ms" => {
            check_args(args, 1, "`sleep_ms`/`kshan_vilamb`", line)?;
            let ms = want_int(&args[0], "`sleep_ms`", "an Int", line)?;
            stdlib::sleep_ms(ms).map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
            Value::Unit
        }
        "format_utc" => {
            check_args(args, 1, "`format_utc`/`utc_lekha`", line)?;
            let secs = want_int(&args[0], "`format_utc`", "an Int", line)?;
            Value::Str(
                stdlib::format_utc(secs).map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?,
            )
        }
        "parse_utc" => {
            check_args(args, 1, "`parse_utc`/`utc_patha`", line)?;
            let s = want_str(&args[0], "`parse_utc`", "a Str", line)?;
            match stdlib::parse_utc(s) {
                Some(v) => some(Type::Int, Value::Int(v)),
                None => none(Type::Int),
            }
        }
        "lines" => {
            check_args(args, 1, "`lines`/`pankti_vibhaj`", line)?;
            let s = want_str(&args[0], "`lines`", "a Str", line)?;
            str_array(stdlib::string_lines(s))
        }
        "pad_start" | "pad_end" => {
            let label = if canon == "pad_start" {
                "`pad_start`/`adi_purnay`"
            } else {
                "`pad_end`/`anta_purnay`"
            };
            check_args(args, 3, label, line)?;
            let s = want_str(&args[0], label, "a Str", line)?;
            let width = want_int(&args[1], label, "an Int width", line)?;
            let fill = want_str(&args[2], label, "a Str fill", line)?;
            let out = stdlib::pad_string(s, width, fill, canon == "pad_start")
                .map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
            Value::Str(out)
        }
        "is_ascii" => {
            check_args(args, 1, "`is_ascii`/`ascii_pariksha`", line)?;
            let s = want_str(&args[0], "`is_ascii`", "a Str", line)?;
            Value::Bool(stdlib::is_ascii(s))
        }
        "sha256" => {
            check_args(args, 1, "`sha256`/`sara_lekha`", line)?;
            let s = want_str(&args[0], "`sha256`", "a Str", line)?;
            Value::Str(stdlib::sha256_hex(s))
        }
        "hmac_sha256" => {
            check_args(args, 2, "`hmac_sha256`/`sara_lekha_kunjika`", line)?;
            let key = want_str(&args[0], "`hmac_sha256`", "a Str key", line)?;
            let msg = want_str(&args[1], "`hmac_sha256`", "a Str message", line)?;
            Value::Str(stdlib::hmac_sha256_hex(key, msg))
        }
        "random_bytes" => {
            check_args(args, 1, "`random_bytes`/`yadricchha_ank`", line)?;
            let n = want_int(&args[0], "`random_bytes`", "an Int count", line)?;
            let bytes =
                stdlib::random_bytes(n).map_err(|e| EvalErr::Error(format!("{}: {}", line, e)))?;
            int_array(bytes)
        }
        "constant_time_eq" => {
            check_args(args, 2, "`constant_time_eq`/`samay_samata_pariksha`", line)?;
            let a = want_str(&args[0], "`constant_time_eq`", "a Str", line)?;
            let b = want_str(&args[1], "`constant_time_eq`", "a Str", line)?;
            Value::Bool(stdlib::constant_time_eq(a, b))
        }
        "tcp_connect" => {
            let label = "`tcp_connect`/`tcp_yojay`";
            check_args(args, 3, label, line)?;
            let host = want_str(&args[0], label, "a Str host", line)?;
            let port = want_int(&args[1], label, "an Int port", line)?;
            let timeout = want_int(&args[2], label, "an Int timeout", line)?;
            match netlib::tcp_connect(host, port, timeout) {
                Ok(h) => result_ok(Type::Int, Value::Int(h)),
                Err(e) => result_err(Type::Int, e),
            }
        }
        "tcp_listen" => {
            let label = "`tcp_listen`/`tcp_pratiksha`";
            check_args(args, 2, label, line)?;
            let host = want_str(&args[0], label, "a Str host", line)?;
            let port = want_int(&args[1], label, "an Int port", line)?;
            match netlib::tcp_listen(host, port) {
                Ok(h) => result_ok(Type::Int, Value::Int(h)),
                Err(e) => result_err(Type::Int, e),
            }
        }
        "tcp_accept" => {
            let label = "`tcp_accept`/`tcp_svikar`";
            check_args(args, 2, label, line)?;
            let h = want_int(&args[0], label, "an Int listener handle", line)?;
            let timeout = want_int(&args[1], label, "an Int timeout", line)?;
            match netlib::tcp_accept(h, timeout) {
                Ok(s) => result_ok(Type::Int, Value::Int(s)),
                Err(e) => result_err(Type::Int, e),
            }
        }
        "tcp_read" => {
            let label = "`tcp_read`/`tcp_patha`";
            check_args(args, 3, label, line)?;
            let h = want_int(&args[0], label, "an Int socket handle", line)?;
            let max = want_int(&args[1], label, "an Int max_bytes", line)?;
            let timeout = want_int(&args[2], label, "an Int timeout", line)?;
            match netlib::tcp_read(h, max, timeout) {
                Ok(s) => result_ok(Type::Str, Value::Str(s)),
                Err(e) => result_err(Type::Str, e),
            }
        }
        "tcp_read_bytes" => {
            let label = "`tcp_read_bytes`/`tcp_ank_patha`";
            check_args(args, 3, label, line)?;
            let h = want_int(&args[0], label, "an Int socket handle", line)?;
            let max = want_int(&args[1], label, "an Int max_bytes", line)?;
            let timeout = want_int(&args[2], label, "an Int timeout", line)?;
            let ok = Type::Array(Box::new(Type::Int));
            match netlib::tcp_read_bytes(h, max, timeout) {
                Ok(b) => result_ok(ok, int_array(b)),
                Err(e) => result_err(ok, e),
            }
        }
        "tcp_read_until" => {
            let label = "`tcp_read_until`/`tcp_sima_patha`";
            check_args(args, 4, label, line)?;
            let h = want_int(&args[0], label, "an Int socket handle", line)?;
            let delim = want_str(&args[1], label, "a Str delimiter", line)?;
            let max = want_int(&args[2], label, "an Int max_bytes", line)?;
            let timeout = want_int(&args[3], label, "an Int timeout", line)?;
            match netlib::tcp_read_until(h, delim, max, timeout) {
                Ok(s) => result_ok(Type::Str, Value::Str(s)),
                Err(e) => result_err(Type::Str, e),
            }
        }
        "tcp_read_exact" => {
            let label = "`tcp_read_exact`/`tcp_nishchit_patha`";
            check_args(args, 3, label, line)?;
            let h = want_int(&args[0], label, "an Int socket handle", line)?;
            let count = want_int(&args[1], label, "an Int byte count", line)?;
            let timeout = want_int(&args[2], label, "an Int timeout", line)?;
            let ok = Type::Array(Box::new(Type::Int));
            match netlib::tcp_read_exact(h, count, timeout) {
                Ok(b) => result_ok(ok, int_array(b)),
                Err(e) => result_err(ok, e),
            }
        }
        "tcp_write" => {
            let label = "`tcp_write`/`tcp_lekha`";
            check_args(args, 3, label, line)?;
            let h = want_int(&args[0], label, "an Int socket handle", line)?;
            let text = want_str(&args[1], label, "a Str", line)?;
            let timeout = want_int(&args[2], label, "an Int timeout", line)?;
            match netlib::tcp_write(h, text, timeout) {
                Ok(n) => result_ok(Type::Int, Value::Int(n)),
                Err(e) => result_err(Type::Int, e),
            }
        }
        "tcp_write_bytes" => {
            let label = "`tcp_write_bytes`/`tcp_ank_lekha`";
            check_args(args, 3, label, line)?;
            let h = want_int(&args[0], label, "an Int socket handle", line)?;
            let bytes = want_int_arr(&args[1], label, line)?;
            let timeout = want_int(&args[2], label, "an Int timeout", line)?;
            match netlib::tcp_write_bytes(h, &bytes, timeout) {
                Ok(n) => result_ok(Type::Int, Value::Int(n)),
                Err(e) => result_err(Type::Int, e),
            }
        }
        "tcp_shutdown" => {
            let label = "`tcp_shutdown`/`tcp_ardh_bandh`";
            check_args(args, 2, label, line)?;
            let h = want_int(&args[0], label, "an Int socket handle", line)?;
            let how = want_str(&args[1], label, "a Str direction", line)?;
            match netlib::tcp_shutdown(h, how) {
                Ok(v) => result_ok(Type::Bool, Value::Bool(v)),
                Err(e) => result_err(Type::Bool, e),
            }
        }
        "tcp_close" | "udp_close" => {
            let label = if canon == "tcp_close" {
                "`tcp_close`/`tcp_bandh`"
            } else {
                "`udp_close`/`udp_bandh`"
            };
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int socket handle", line)?;
            match netlib::socket_close(h, canon) {
                Ok(v) => result_ok(Type::Bool, Value::Bool(v)),
                Err(e) => result_err(Type::Bool, e),
            }
        }
        "tcp_local_port" => {
            let label = "`tcp_local_port`/`tcp_sthaniya_dvar`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int socket handle", line)?;
            match netlib::tcp_local_port(h, canon) {
                Ok(p) => result_ok(Type::Int, Value::Int(p)),
                Err(e) => result_err(Type::Int, e),
            }
        }
        "tcp_local_addr" => {
            let label = "`tcp_local_addr`/`tcp_sva_pata`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int socket handle", line)?;
            match netlib::tcp_local_addr(h, canon) {
                Ok(s) => result_ok(Type::Str, Value::Str(s)),
                Err(e) => result_err(Type::Str, e),
            }
        }
        "tcp_peer_addr" => {
            let label = "`tcp_peer_addr`/`tcp_para_pata`";
            check_args(args, 1, label, line)?;
            let h = want_int(&args[0], label, "an Int socket handle", line)?;
            match netlib::tcp_peer_addr(h, canon) {
                Ok(s) => result_ok(Type::Str, Value::Str(s)),
                Err(e) => result_err(Type::Str, e),
            }
        }
        "udp_bind" => {
            let label = "`udp_bind`/`udp_sthapay`";
            check_args(args, 2, label, line)?;
            let host = want_str(&args[0], label, "a Str host", line)?;
            let port = want_int(&args[1], label, "an Int port", line)?;
            match netlib::udp_bind(host, port) {
                Ok(h) => result_ok(Type::Int, Value::Int(h)),
                Err(e) => result_err(Type::Int, e),
            }
        }
        "udp_send_to" => {
            let label = "`udp_send_to`/`udp_preshay`";
            check_args(args, 5, label, line)?;
            let h = want_int(&args[0], label, "an Int socket handle", line)?;
            let host = want_str(&args[1], label, "a Str host", line)?;
            let port = want_int(&args[2], label, "an Int port", line)?;
            let text = want_str(&args[3], label, "a Str payload", line)?;
            let timeout = want_int(&args[4], label, "an Int timeout", line)?;
            match netlib::udp_send_to(h, host, port, text, timeout) {
                Ok(n) => result_ok(Type::Int, Value::Int(n)),
                Err(e) => result_err(Type::Int, e),
            }
        }
        "udp_recv_from" => {
            let label = "`udp_recv_from`/`udp_praap`";
            check_args(args, 3, label, line)?;
            let h = want_int(&args[0], label, "an Int socket handle", line)?;
            let max = want_int(&args[1], label, "an Int max_bytes", line)?;
            let timeout = want_int(&args[2], label, "an Int timeout", line)?;
            let ok = Type::Tuple(vec![Type::Str, Type::Str, Type::Int]);
            match netlib::udp_recv_from(h, max, timeout) {
                Ok((payload, host, port)) => result_ok(
                    ok,
                    Value::Tuple(vec![
                        Value::Str(payload),
                        Value::Str(host),
                        Value::Int(port),
                    ]),
                ),
                Err(e) => result_err(ok, e),
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(out))
}
