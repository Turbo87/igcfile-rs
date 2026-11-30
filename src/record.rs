pub mod a;

pub use a::ARecord;

/// A record of an IGC file, named by the letter that starts its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record {
    A(ARecord),
}
