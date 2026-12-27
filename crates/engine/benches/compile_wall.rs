//! Wall-clock time of `vc check` on a 1,000-file project: cold, warm, with one file changed, warm
//! with a dataset and a hook, and warm with an unrelated file added (D1763, D1764).
//! `scripts/bench-budgets.sh` holds the medians to the D120 budgets.

use std::hint;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};

mod fixture;

use fixture::{Bench, Scenario};

fn compile(c: &mut Criterion) {
    let bench = Bench::prepare();
    let mut group = c.benchmark_group("compile");
    group.sample_size(20);
    let scenarios = [
        ("cold_1000", Scenario::Cold),
        ("warm_1000", Scenario::Warm),
        ("changed_1000", Scenario::Changed),
        ("warm_data_1000", Scenario::WarmData),
        ("unrelated_1000", Scenario::Unrelated),
    ];
    for (id, scenario) in scenarios {
        group.bench_function(id, |b| {
            b.iter_batched(
                || bench.engine(scenario),
                |engine| {
                    let count = fixture::check(&engine);
                    (engine, hint::black_box(count))
                },
                BatchSize::PerIteration,
            );
        });
    }
    group.finish();
}

criterion_group!(benches, compile);
criterion_main!(benches);
