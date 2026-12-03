//! Compares reading whole files with `igcfile` and the `igc` crate.
//!
//! ```text
//! cargo bench --bench reader
//! ```

use std::hint::black_box;

use bytes::Bytes;
use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use igcfile::{Policy, Reader};

/// Files of the go-igc test suite in three sizes.
const FILES: [(&str, &str); 3] = [
    ("0050.igc", include_str!("../tests/go-igc/0050.igc")),
    ("0010.igc", include_str!("../tests/go-igc/0010.igc")),
    ("45bvafx1.igc", include_str!("../tests/go-igc/45bvafx1.igc")),
];

fn read(c: &mut Criterion) {
    for (name, content) in FILES {
        let mut group = c.benchmark_group(name);
        group.throughput(Throughput::Bytes(content.len() as u64));

        let bytes = Bytes::from_static(content.as_bytes());
        let policies = [("lenient", Policy::lenient()), ("strict", Policy::strict())];
        for (policy_name, policy) in policies {
            group.bench_function(format!("igcfile {policy_name}"), |b| {
                b.iter(|| {
                    for line in Reader::new(bytes.clone(), policy) {
                        let _ = black_box(line);
                    }
                });
            });
        }

        group.bench_function("igc", |b| {
            b.iter(|| {
                for record in igc::parse_records(black_box(content)) {
                    let _ = black_box(record);
                }
            });
        });

        group.finish();
    }
}

criterion_group!(benches, read);
criterion_main!(benches);
