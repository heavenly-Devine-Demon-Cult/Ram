use crate::common::*;

#[test]
fn float_mod_rem_trait_and_tuple_ordering_match_across_modes() {
    let src = r#"// Float modulo
println("fmod1=", 5.0 % 2.0)
println("fmod2=", 7.5 % 2.0)
println("fmod3=", 5 % 2.5)
println("fmod4=", 5.5 % 2)

// Rem operator trait on a user-defined struct
struct Wrap {
    n: Int,
}

impl Rem for Wrap {
    fn rem(self, rhs: Self) -> Self {
        return Self { n: self.n % rhs.n }
    }
}

let a = Wrap { n: 17 }
let b = Wrap { n: 5 }
let c = a % b
println("rem=", c.n)

// Tuple lexicographical ordering (flat, mixed, and nested)
let t1 = (1, "alpha")
let t2 = (1, "beta")
let t3 = (2, "alpha")
println("t_lt=", t1 < t2, " ", t2 < t3, " ", t3 < t1)
println("t_le=", t1 <= t1, " ", t2 <= t1)
println("t_gt=", t3 > t2, " ", t1 > t2)
println("t_ge=", t2 >= t2, " ", t1 >= t2)

let n1 = ((1, 2), false)
let n2 = ((1, 2), true)
let n3 = ((1, 3), false)
println("nest=", n1 < n2, " ", n2 < n3, " ", n3 > n1)
"#;
    let expected = "\
fmod1=1
fmod2=1.5
fmod3=0
fmod4=1.5
rem=2
t_lt=true true false
t_le=true false
t_gt=true false
t_ge=true false
nest=true true true
";
    let dir = workdir("operators_v2");
    let file = dir.join("ops.ram");
    fs::write(&file, src).unwrap();

    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp operators_v2 failed: {err}");
    assert_eq!(out, expected);

    if let Some((nok, nout, nerr)) = build_and_run("operators_v2_n", &file) {
        assert!(nok, "native operators_v2 failed: {nerr}");
        assert_eq!(nout, expected);
    }
}
