use crate::common::*;

#[test]
fn stdlib_regex_engine_matches_across_interpreter_and_native() {
    let src = r##"agama "std:regex" as re

fn unwrap_bool(r: Result<Bool, Str>) -> Bool {
    return match r {
        Result.Ok(v) => v,
        Result.Err(_) => false,
    }
}

fn unwrap_str(r: Result<Str, Str>) -> Str {
    return match r {
        Result.Ok(v) => v,
        Result.Err(e) => "ERR:" + e,
    }
}

println("digits=", unwrap_bool(re.is_match("^\\d+$", "12345")))
println("digits_bad=", unwrap_bool(re.melan_asti("^\\d+$", "12a45")))
println("alt=", unwrap_bool(re.is_match("cat|dog", "my dog")))
println("class=", unwrap_bool(re.is_match("[a-z]+-[0-9]+", "ram-60")))
println("neg_class=", unwrap_bool(re.is_match("^[^0-9]+$", "abc")))
println("lazy=", match re.find("<.*?>", "<a><b>") {
    Result.Ok(opt) => match opt {
        Option.Some(m) => m.text,
        Option.None => "none",
    },
    Result.Err(e) => "ERR:" + e,
})

println("groups=", match re.anveshan("(\\w+)=(\\d+)", "count=42") {
    Result.Ok(opt) => match opt {
        Option.Some(m) => m.text + "|" + m.groups[0] + "|" + m.groups[1],
        Option.None => "none",
    },
    Result.Err(e) => "ERR:" + e,
})

println("all=", match re.sab_anveshan("\\d+", "a1 b22 c333") {
    Result.Ok(ms) => to_str(len(ms)) + ":" + ms[0].text + "," + ms[1].text + "," + ms[2].text,
    Result.Err(e) => "ERR:" + e,
})

println("rep1=", unwrap_str(re.replace("\\d+", "x=10 y=20", "#")))
println("repall=", unwrap_str(re.sab_pratisthap("\\d+", "x=10 y=20", "#")))
println("split=", match re.vibhaj("\\s*,\\s*", "a, b ,c") {
    Result.Ok(parts) => join(parts, "|"),
    Result.Err(e) => "ERR:" + e,
})
println("bad_cls=", unwrap_str(match re.is_match("[abc", "a") {
    Result.Ok(_) => Result<Str, Str>.Ok("ok"),
    Result.Err(e) => Result<Str, Str>.Err(e),
}))
"##;
    let expected = "\
digits=true
digits_bad=false
alt=true
class=true
neg_class=true
lazy=<a>
groups=count=42|count|42
all=3:1,22,333
rep1=x=# y=20
repall=x=# y=#
split=a|b|c
bad_cls=ERR:unclosed character class `[`
";
    let dir = workdir("stdlib_regex");
    let file = dir.join("regex_test.ram");
    fs::write(&file, src).unwrap();

    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp regex failed: {err}");
    assert_eq!(out, expected);

    if let Some((nok, nout, nerr)) = build_and_run("stdlib_regex_n", &file) {
        assert!(nok, "native regex failed: {nerr}");
        assert_eq!(nout, expected);
    }
}

#[test]
fn stdlib_datetime_matches_across_interpreter_and_native() {
    let src = r#"agama "std:datetime" as dt

let epoch = dt.from_unix_s(0)
println("epoch=", dt.format_iso(epoch), " ", dt.weekday_name(epoch))

let pre = dt.from_unix_s(-86400)
println("pre=", dt.format_date(pre))

println("leap2000=", dt.is_leap_year(2000), " leap1900=", dt.is_leap_year(1900), " feb2024=", dt.days_in_month(2024, 2))

let parsed = match dt.iso_vishleshan("2027-01-01T06:35:00+05:30") {
    Result.Ok(v) => v,
    Result.Err(_) => epoch,
}
println("parsed=", dt.iso_rachna(parsed))
println("parsed_utc=", dt.format_iso(dt.with_offset_minutes(parsed, 0)))
println("doy=", dt.day_of_year(parsed))
let tomorrow = dt.add_days(parsed, 1)
println("tomorrow=", dt.dinanka(tomorrow), " diff=", dt.diff_seconds(tomorrow, parsed))
println("unix_rt=", dt.to_unix_s(dt.from_unix_s(1798785300)))

let bad = match dt.parse_iso("2026-02-30") {
    Result.Ok(_) => "ok",
    Result.Err(e) => e,
}
println("bad=", bad)

let now = dt.samaya_abhi()
println("now_ok=", now.year >= 2024)
"#;
    let expected = "\
epoch=1970-01-01T00:00:00Z Thursday
pre=1969-12-31
leap2000=true leap1900=false feb2024=29
parsed=2027-01-01T06:35:00+05:30
parsed_utc=2027-01-01T01:05:00Z
doy=1
tomorrow=2027-01-02 diff=86400
unix_rt=1798785300
bad=day out of range for month
now_ok=true
";
    let dir = workdir("stdlib_datetime");
    let file = dir.join("datetime_test.ram");
    fs::write(&file, src).unwrap();

    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp datetime failed: {err}");
    assert_eq!(out, expected);

    if let Some((nok, nout, nerr)) = build_and_run("stdlib_datetime_n", &file) {
        assert!(nok, "native datetime failed: {nerr}");
        assert_eq!(nout, expected);
    }
}
