use std::hash::{Hash, Hasher};

use criterion::{
    BenchmarkGroup, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main,
    measurement::WallTime,
};
use patex_succinct::BalancedParenthesis;
use rustc_hash::FxHasher;

criterion_main!(benches);
criterion_group!(benches, all);

fn all(c: &mut Criterion) {
    let seed = Some(0xd8fcf834a455fa37);

    let rng = {
        let seed = seed.unwrap_or_else(|| {
            use std::hash::BuildHasher;
            std::hash::RandomState::new().build_hasher().finish()
        });
        eprintln!("using seed {seed:#x}");
        fastrand::Rng::with_seed(seed)
    };
    // leave rng the same, for predictable results when we reorder benches
    let fork = || rng.clone();
    let buf = &mut Vec::new();

    close(c, fork(), buf);
    open(c, fork(), buf);
    enclose(c, fork(), buf);
    double_enclose(c, fork(), buf);

    first_paren(c, fork(), buf);
    last_paren(c, fork(), buf);
    next_paren(c, fork(), buf);
    prev_paren(c, fork(), buf);
}

fn open(c: &mut Criterion, mut rng: fastrand::Rng, buf: &mut Vec<u8>) {
    let mut g = c.benchmark_group("open");
    for size in [10, 100, 1000, 10_000] {
        let bp = &generate_bp(&mut rng, buf, size);
        let queries = generate_close_parens(&mut rng, bp, 10_000);
        bench_queries(&mut g, bp, &queries, |a| bp.open(a));
    }
}

fn close(c: &mut Criterion, mut rng: fastrand::Rng, buf: &mut Vec<u8>) {
    let mut g = c.benchmark_group("close");
    for size in [10, 100, 1000, 10_000] {
        let bp = &generate_bp(&mut rng, buf, size);
        let queries = generate_open_parens(&mut rng, bp, 10_000);
        bench_queries(&mut g, bp, &queries, |a| bp.close(a));
    }
}

fn enclose(c: &mut Criterion, mut rng: fastrand::Rng, buf: &mut Vec<u8>) {
    let mut g = c.benchmark_group("enclose");
    for size in [10, 100, 1000, 10_000] {
        let bp = &generate_bp(&mut rng, buf, size);
        let queries = generate_open_parens(&mut rng, bp, 10_000);
        bench_queries(&mut g, bp, &queries, |a| bp.enclose(a));
    }
}

fn double_enclose(c: &mut Criterion, mut rng: fastrand::Rng, buf: &mut Vec<u8>) {
    let mut g = c.benchmark_group("double_enclose");
    for size in [10, 100, 1000, 10_000] {
        let bp = &generate_bp(&mut rng, buf, size);
        let queries = generate_double_enclose(&mut rng, bp, 10_000);
        bench_queries(&mut g, bp, &queries, |(a, b)| bp.double_enclose(a, b));
    }
}

fn first_paren(c: &mut Criterion, mut rng: fastrand::Rng, buf: &mut Vec<u8>) {
    let mut g = c.benchmark_group("first_paren");
    for size in [10, 100, 1000, 10_000] {
        let bp = &generate_bp(&mut rng, buf, size);
        let queries = generate_open_parens(&mut rng, bp, 10_000);
        bench_queries(&mut g, bp, &queries, |a| bp.first_paren(a));
    }
}

fn last_paren(c: &mut Criterion, mut rng: fastrand::Rng, buf: &mut Vec<u8>) {
    let mut g = c.benchmark_group("last_paren");
    for size in [10, 100, 1000, 10_000] {
        let bp = &generate_bp(&mut rng, buf, size);
        let queries = generate_open_parens(&mut rng, bp, 10_000);
        bench_queries(&mut g, bp, &queries, |a| bp.last_paren(a));
    }
}

fn next_paren(c: &mut Criterion, mut rng: fastrand::Rng, buf: &mut Vec<u8>) {
    let mut g = c.benchmark_group("next_paren");
    for size in [10, 100, 1000, 10_000] {
        let bp = &generate_bp(&mut rng, buf, size);
        let queries = generate_open_parens(&mut rng, bp, 10_000);
        bench_queries(&mut g, bp, &queries, |a| bp.next_paren(a));
    }
}

fn prev_paren(c: &mut Criterion, mut rng: fastrand::Rng, buf: &mut Vec<u8>) {
    let mut g = c.benchmark_group("prev_paren");
    for size in [10, 100, 1000, 10_000] {
        let bp = &generate_bp(&mut rng, buf, size);
        let queries = generate_open_parens(&mut rng, bp, 10_000);
        bench_queries(&mut g, bp, &queries, |a| bp.prev_paren(a));
    }
}

#[inline(always)]
fn bench_queries<T: Copy, R: Hash>(
    g: &mut BenchmarkGroup<WallTime>,
    bp: &BalancedParenthesis,
    queries: &[T],
    run: impl Fn(T) -> R,
) {
    g.throughput(Throughput::Elements(queries.len() as u64));
    g.bench_function(BenchmarkId::from_parameter(bp.len()), |b| {
        b.iter(|| {
            let mut hasher = FxHasher::default();
            for query in queries.iter().copied() {
                let res = run(query);
                res.hash(&mut hasher);
            }
            let hash = hasher.finish();
            hash
        });
    });
}

fn generate_bp(rng: &mut fastrand::Rng, buf: &mut Vec<u8>, size: usize) -> BalancedParenthesis {
    let mut u = fill_buffer(rng, buf, size * 10);
    BalancedParenthesis::arbitrary_with_size(&mut u, size).unwrap()
}

fn generate_open_parens(
    rng: &mut fastrand::Rng,
    bp: &BalancedParenthesis,
    count: usize,
) -> Vec<usize> {
    let mut queries = Vec::with_capacity(count);
    for _ in 0..count {
        queries.push(generate_open_paren(rng, bp));
    }
    queries
}

fn generate_close_parens(
    rng: &mut fastrand::Rng,
    bp: &BalancedParenthesis,
    count: usize,
) -> Vec<usize> {
    let mut queries = Vec::with_capacity(count);
    for _ in 0..count {
        queries.push(generate_close_paren(rng, bp));
    }
    queries
}

fn generate_double_enclose(
    rng: &mut fastrand::Rng,
    bp: &BalancedParenthesis,
    count: usize,
) -> Vec<(usize, usize)> {
    let mut queries = Vec::with_capacity(count);
    for _ in 0..count {
        let a = generate_open_paren(rng, bp);
        let b = generate_open_paren(rng, bp);
        queries.push((a, b));
    }
    queries
}

fn generate_open_paren(u: &mut fastrand::Rng, bp: &BalancedParenthesis) -> usize {
    let mut paren = u.usize(0..bp.len());
    if bp.is_close(paren) {
        paren = bp.open(paren);
    }
    paren
}

fn generate_close_paren(u: &mut fastrand::Rng, bp: &BalancedParenthesis) -> usize {
    let mut paren = u.usize(0..bp.len());
    if bp.is_open(paren) {
        paren = bp.close(paren);
    }
    paren
}

fn fill_buffer<'a>(
    rng: &mut fastrand::Rng,
    buf: &'a mut Vec<u8>,
    size: usize,
) -> arbitrary::Unstructured<'a> {
    buf.clear();
    buf.reserve(size + 8);
    while buf.len() < size {
        buf.extend(rng.u64(..).to_le_bytes());
    }
    arbitrary::Unstructured::new(buf)
}
