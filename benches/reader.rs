//! Compares reading whole files with `igcfile` and the `igc` crate.
//!
//! ```text
//! cargo bench --bench reader
//! ```

use std::hint::black_box;

use bytes::Bytes;
use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use igcfile::{Policy, Reader};

use crate::common::FILES;

mod common;

fn read(c: &mut Criterion) {
    for (name, content) in FILES {
        let mut group = c.benchmark_group(format!("read/{name}"));
        group.throughput(Throughput::Bytes(content.len() as u64));

        let bytes = Bytes::from(content.as_bytes().to_vec());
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
                // Real input first has to pass the UTF-8 check of `str`, as in
                // `read_to_string()`.
                let content = str::from_utf8(black_box(&bytes)).unwrap();
                for record in igc::parse_records(content) {
                    let _ = black_box(record);
                }
            });
        });

        group.finish();
    }
}

criterion_group!(benches, read);
criterion_main!(benches);
