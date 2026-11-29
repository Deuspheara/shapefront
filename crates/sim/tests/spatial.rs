use shapefront_sim::{Fx, SimRng, SpatialHash, Vec2Fx};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;
// Per-thread counter so parallel tests don't pollute each other.
thread_local! { static ALLOCS: Cell<usize> = const { Cell::new(0) }; }
fn allocs() -> usize {
    ALLOCS.with(|c| c.get())
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.with(|c| c.set(c.get() + 1));
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l)
    }
}
#[global_allocator]
static A: Counting = Counting;

fn points(n: usize, seed: u64, size: u32) -> (Vec<Fx>, Vec<Fx>) {
    let mut r = SimRng::new(seed);
    let xs = (0..n)
        .map(|_| Fx::from_bits(r.below(size << 12) as i32))
        .collect();
    let ys = (0..n)
        .map(|_| Fx::from_bits(r.below(size << 12) as i32))
        .collect();
    (xs, ys)
}

fn brute(xs: &[Fx], ys: &[Fx], c: Vec2Fx, r: Fx) -> Vec<usize> {
    let r2 = r * r;
    (0..xs.len())
        .filter(|&i| Vec2Fx::new(xs[i] - c.x, ys[i] - c.y).len_sq() <= r2)
        .collect()
}

#[test]
fn query_matches_brute_force_and_no_allocs() {
    let (xs, ys) = points(2000, 5, 256);
    let mut g = SpatialHash::new(256, 3, 2000);
    g.rebuild(&xs, &ys);
    let mut out: Vec<usize> = Vec::with_capacity(2000);
    let mut qr = SimRng::new(9);
    let mut cases = Vec::new();
    for _ in 0..50 {
        let c = Vec2Fx::new(
            Fx::from_bits(qr.below(256 << 12) as i32),
            Fx::from_bits(qr.below(256 << 12) as i32),
        );
        cases.push((c, Fx::from_bits(qr.below(20 << 12) as i32 + 1)));
    }
    let mut results = Vec::with_capacity(cases.len());
    for (c, r) in &cases {
        out.clear();
        g.query(&xs, &ys, *c, *r, |i| out.push(i));
        let mut got = out.clone(); // allocates; excluded from the measured window below
        got.sort_unstable();
        results.push(got);
    }
    // Allocation-free check: rebuild + query with no clones.
    let start = allocs();
    for _ in 0..10 {
        g.rebuild(&xs, &ys);
        for (c, r) in &cases {
            out.clear();
            g.query(&xs, &ys, *c, *r, |i| out.push(i));
        }
    }
    assert_eq!(allocs(), start, "hot loop allocated");
    for ((c, r), got) in cases.iter().zip(&results) {
        assert_eq!(got, &brute(&xs, &ys, *c, *r));
    }
}

#[test]
fn query_order_is_deterministic() {
    let (xs, ys) = points(500, 1, 128);
    let mut a = SpatialHash::new(128, 3, 500);
    let mut b = SpatialHash::new(128, 3, 500);
    a.rebuild(&xs, &ys);
    b.rebuild(&xs, &ys);
    let c = Vec2Fx::new(Fx::from_int(60), Fx::from_int(60));
    let (mut ra, mut rb) = (Vec::new(), Vec::new());
    a.query(&xs, &ys, c, Fx::from_int(15), |i| ra.push(i));
    b.query(&xs, &ys, c, Fx::from_int(15), |i| rb.push(i));
    assert_eq!(ra, rb);
    assert!(!ra.is_empty());
}

#[test]
fn edge_and_out_of_range_positions_clamp() {
    let xs = [Fx::from_int(-5), Fx::from_int(300), Fx::ZERO];
    let ys = [Fx::from_int(-5), Fx::from_int(300), Fx::ZERO];
    let mut g = SpatialHash::new(64, 3, 3);
    g.rebuild(&xs, &ys);
    let mut got = Vec::new();
    g.query(&xs, &ys, Vec2Fx::ZERO, Fx::from_int(10), |i| got.push(i));
    assert_eq!(got, vec![0, 2]);
}

#[test]
fn sim_step_is_allocation_free() {
    let mut s = shapefront_sim::Sim::random(3, 2000);
    s.step(); // warm up
    let start = allocs();
    for _ in 0..20 {
        s.step();
    }
    assert_eq!(allocs(), start, "Sim::step allocated");
}

#[test]
fn projectile_pool_is_allocation_free() {
    use shapefront_sim::Sim;
    let mut s = Sim::random(3, 1000);
    for k in 0..20_000 {
        let at = Vec2Fx::new(Fx::from_int(k % 1000), Fx::from_int(k / 20));
        s.projectiles.spawn(
            at,
            Vec2Fx::new(Fx::from_bits(300), Fx::ZERO),
            1,
            (k % 2) as u8,
            100,
        );
    }
    s.step();
    let start = allocs();
    for _ in 0..30 {
        s.step();
    }
    assert_eq!(allocs(), start, "step with 20k projectiles allocated");
}
