pub mod a;
pub mod l;

pub use a::ARecord;
pub use l::LRecord;

/// A record of an IGC file, named by the letter that starts its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record {
    A(ARecord),
    L(LRecord),
}
