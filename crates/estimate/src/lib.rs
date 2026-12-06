mod design;
mod dist;
mod error;
mod estore;
mod fverror;
mod fvparse;
mod ols;
mod table;
mod tsops;

pub use design::{expand, Design, DesignColumn};
pub use dist::{f_upper_tail, t_quantile, t_two_sided_p};
pub use error::EstimateError;
pub use estore::EStore;
pub use fverror::FvError;
pub use fvparse::{parse_terms, Base, Factor, Kind, Term, TsKind, TsOp};
pub use ols::{ols, OlsFit};
pub use table::coefficient_table;
pub use tsops::TsSet;
