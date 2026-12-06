mod bytes;
mod error;
mod header;
mod metadata;

pub use error::DtaError;
pub use header::{read_header, ByteOrder, Header, Layout, Release};
pub use metadata::{read_metadata, Metadata, VarType, Variable};
