mod dist;
mod error;
mod estore;
mod ols;
mod table;

pub use dist::{f_upper_tail, t_quantile, t_two_sided_p};
pub use error::EstimateError;
pub use estore::EStore;
pub use ols::{ols, OlsFit};
pub use table::coefficient_table;
