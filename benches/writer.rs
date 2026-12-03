//! Compares how long `igcfile` and the `igc` crate take to write whole files.
//!
//! ```text
//! cargo bench --bench writer
//! ```

use std::io::Write;

use bytes::Bytes;
use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use igcfile::{Policy, Reader, Record, Writer};

use crate::common::FILES;

mod common;

/// Writes the records of each file with `igcfile` and with the `igc` crate.
///
/// Each crate reads the file once before the measurement starts.
fn write(c: &mut Criterion) {
    for (name, content) in FILES {
        let mut group = c.benchmark_group(format!("write/{name}"));
        group.throughput(Throughput::Bytes(content.len() as u64));

        let records = Reader::new(Bytes::from_static(content.as_bytes()), Policy::lenient())
            .map(|line| line.unwrap().record)
            .collect::<Vec<Record>>();
        group.bench_function("igcfile", |b| {
            b.iter(|| {
                let mut writer = Writer::new(Vec::with_capacity(content.len()));
                for record in &records {
                    writer.write(record).unwrap();
                }
                writer.into_inner()
            });
        });

        let records = igc::parse_records(content)
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        group.bench_function("igc", |b| {
            b.iter(|| {
                let mut output = Vec::with_capacity(content.len());
                for record in &records {
                    write!(output, "{record}\r\n").unwrap();
                }
                output
            });
        });

        group.finish();
    }
}

criterion_group!(benches, write);
criterion_main!(benches);
