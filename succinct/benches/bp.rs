use std::hash::{Hash, Hasher};

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use patex_succinct::BalancedParenthesis;
use rustc_hash::FxHasher;

criterion_main!(benches);
criterion_group!(benches, double_enclose);

fn double_enclose(c: &mut Criterion) {
    let seed = Some(0xd8fcf834a455fa37);

    let mut rng = {
        let seed = seed.unwrap_or_else(|| {
            use std::hash::BuildHasher;
            std::hash::RandomState::new().build_hasher().finish()
        });
        eprintln!("using seed {seed:#x}");
        fastrand::Rng::with_seed(seed)
    };
    let buf = &mut Vec::new();

    let mut g = c.benchmark_group("double_enclose");
    for size in [10, 100, 1000, 10_000] {
        let bp = &generate_bp(&mut rng, buf, size);
        let queries = generate_double_enclose(&mut rng, bp, 10_000);

        g.throughput(Throughput::Elements(queries.len() as u64));
        g.bench_function(BenchmarkId::from_parameter(size), |b| {
            b.iter(|| {
                let mut hasher = FxHasher::default();
                for (a, b) in queries.iter().copied() {
                    let res = bp.double_enclose(a, b);
                    res.hash(&mut hasher);
                }
                let hash = hasher.finish();
                hash
            });
        });
    }
}

fn generate_bp(rng: &mut fastrand::Rng, buf: &mut Vec<u8>, size: usize) -> BalancedParenthesis {
    let mut u = fill_buffer(rng, buf, size * 10);
    BalancedParenthesis::arbitrary_with_size(&mut u, size).unwrap()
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
