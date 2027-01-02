use crate::common::*;

#[test]
fn for_and_lambda_destructuring_match_across_modes() {
    let src = r#"struct Point {
    x: Int,
    y: Int,
}

// Tuple destructuring over map.iter()
let mut scores: Map<Int> = Map<Int>()
scores["a"] = 10
scores["b"] = 20
let mut total = 0
for (k, v) in scores.iter() {
    println("kv=", k, ":", v)
    total += v
}
println("total=", total)

// Nested tuple destructuring with enumerate()
for (i, (k, v)) in scores.iter().enumerate() {
    println("ekv=", i, ":", k, "=", v)
}

// Struct destructuring in for loop
let pts = [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }]
for Point { x, y } in pts {
    println("pt=", x, ",", y)
}

// Mixed nested tuple + struct destructuring
let labeled = [("p1", Point { x: 5, y: 6 }), ("p2", Point { x: 7, y: 8 })]
for (name, Point { x, y }) in labeled {
    println("lbl=", name, ":", x + y)
}

// Wildcard loop variable
let mut ticks = 0
for _ in 0..3 {
    ticks += 1
}
println("ticks=", ticks)

// Lambda parameter destructuring (tuple + struct + higher-order map)
let add_pair = fn((a, b): (Int, Int)) -> Int { return a + b }
println("pair_sum=", add_pair((11, 31)))

let sums = map(pts, fn(Point { x, y }: Point) -> Int { return x + y })
println("sums=", sums)

// Nested destructuring for loops (no temp variable collision)
let pairs = [(1, 2), (3, 4)]
let mut prod_sum = 0
for (a, b) in pairs {
    for (c, d) in pairs {
        prod_sum += (a + b) * (c + d)
    }
}
println("nested=", prod_sum)
"#;
    let expected = "\
kv=a:10
kv=b:20
total=30
ekv=0:a=10
ekv=1:b=20
pt=1,2
pt=3,4
lbl=p1:11
lbl=p2:15
ticks=3
pair_sum=42
sums=[3, 7]
nested=100
";
    let dir = workdir("destructuring_v2");
    let file = dir.join("destruct.ram");
    fs::write(&file, src).unwrap();

    let (ok, out, err) = run_file(&file);
    assert!(ok, "interp destructuring_v2 failed: {err}");
    assert_eq!(out, expected);

    if let Some((nok, nout, nerr)) = build_and_run("destructuring_v2_n", &file) {
        assert!(nok, "native destructuring_v2 failed: {nerr}");
        assert_eq!(nout, expected);
    }
}
