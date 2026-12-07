use std::collections::BTreeMap;

use crate::dist::f_upper_tail;
use crate::OlsFit;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EStore {
    pub scalars: BTreeMap<String, f64>,
    pub macros: BTreeMap<String, String>,
    pub b: Vec<f64>,
    pub v: Vec<Vec<f64>>,
    pub names: Vec<String>,
    pub sample: Vec<bool>,
}

impl EStore {
    pub fn from_ols(fit: &OlsFit, depvar: &str, names: Vec<String>) -> EStore {
        let scalars = [
            ("N", fit.n as f64),
            ("df_m", fit.df_m as f64),
            ("df_r", fit.df_r as f64),
            ("mss", fit.mss),
            ("rss", fit.rss),
            ("r2", fit.r2),
            ("r2_a", fit.r2_a),
            ("F", fit.f),
            ("rmse", fit.rmse),
            ("ll", fit.ll),
            ("p", f_upper_tail(fit.f, fit.df_m as f64, fit.df_r as f64)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        let macros = [
            ("cmd", "regress"),
            ("depvar", depvar),
            ("vce", "ols"),
            ("title", "Linear regression"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        EStore {
            scalars,
            macros,
            b: fit.b.clone(),
            v: fit.v.clone(),
            names,
            sample: Vec::new(),
        }
    }
}
