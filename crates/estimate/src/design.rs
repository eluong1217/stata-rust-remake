use crate::fverror::FvError;
use crate::fvparse::{Base, Factor, Kind, Term};
use crate::tsops::TsSet;
use std::collections::{HashMap, HashSet};

const MAX_LEVEL: f64 = 32740.0;

#[derive(Debug, Clone, PartialEq)]
pub struct DesignColumn {
    pub name: String,
    pub base: bool,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Design {
    pub columns: Vec<DesignColumn>,
    pub sample: Vec<bool>,
}

fn resolve(
    factor: &Factor,
    vars: &HashMap<String, Vec<f64>>,
    ts: Option<&TsSet>,
) -> Result<Vec<f64>, FvError> {
    let raw = vars
        .get(&factor.var)
        .ok_or_else(|| FvError::NotFound(factor.var.clone()))?;
    if factor.ts.is_empty() {
        return Ok(raw.clone());
    }
    Ok(ts.ok_or(FvError::NotTsset)?.apply(raw, &factor.ts))
}

fn ts_prefix(factor: &Factor) -> String {
    factor.ts.iter().map(ToString::to_string).collect()
}

fn in_sample(values: &[f64], sample: &[bool]) -> Vec<f64> {
    values
        .iter()
        .zip(sample)
        .filter(|(_, s)| **s)
        .map(|(&v, _)| v)
        .collect()
}

fn levels_of(compact: &[f64]) -> Result<Vec<i64>, FvError> {
    if compact
        .iter()
        .any(|v| v.fract() != 0.0 || !(0.0..=MAX_LEVEL).contains(v))
    {
        return Err(FvError::BadFactorValue);
    }
    let mut levels: Vec<i64> = compact.iter().map(|&v| v as i64).collect();
    levels.sort_unstable();
    levels.dedup();
    Ok(levels)
}

fn indicator(compact: &[f64], level: i64) -> Vec<f64> {
    compact
        .iter()
        .map(|&v| f64::from(v as i64 == level))
        .collect()
}

fn pieces(
    factor: &Factor,
    values: &[f64],
    sample: &[bool],
    alone: bool,
) -> Result<Vec<DesignColumn>, FvError> {
    let var = &factor.var;
    let compact = in_sample(values, sample);
    let column = |name: String, base: bool, values: Vec<f64>| DesignColumn { name, base, values };
    match factor.kind {
        Kind::Continuous => {
            let name = format!("{}{var}", ts_prefix(factor));
            let label = if alone { name } else { format!("c.{name}") };
            Ok(vec![column(label, false, compact)])
        }
        Kind::Level(l) => {
            levels_of(&compact)?;
            Ok(vec![column(
                format!("{l}.{var}"),
                false,
                indicator(&compact, l),
            )])
        }
        Kind::Factor(base) => {
            let levels = levels_of(&compact)?;
            let base_level = match base {
                Base::Lowest => levels.first().copied(),
                Base::NoBase => None,
                Base::Value(b) => Some(b),
            };
            Ok(levels
                .iter()
                .map(|&l| {
                    let is_base = base_level == Some(l);
                    let marker = if is_base { "b" } else { "" };
                    column(
                        format!("{l}{marker}.{var}"),
                        is_base,
                        indicator(&compact, l),
                    )
                })
                .collect())
        }
    }
}

fn product(options: Vec<Vec<DesignColumn>>) -> Vec<DesignColumn> {
    let mut options = options.into_iter();
    let Some(first) = options.next() else {
        return Vec::new();
    };
    options.fold(first, |columns, choices| {
        columns
            .iter()
            .flat_map(|col| {
                choices.iter().map(move |p| DesignColumn {
                    name: format!("{}#{}", col.name, p.name),
                    base: col.base || p.base,
                    values: col
                        .values
                        .iter()
                        .zip(&p.values)
                        .map(|(a, b)| a * b)
                        .collect(),
                })
            })
            .collect()
    })
}

fn has_main_effect(terms: &[Term], factor: &Factor) -> bool {
    terms.iter().any(|t| {
        matches!(t.as_slice(), [f] if f.var == factor.var && f.ts == factor.ts
            && matches!(f.kind, Kind::Factor(_)))
    })
}

fn unbased(terms: &[Term]) -> Vec<Term> {
    terms
        .iter()
        .map(|term| {
            term.iter()
                .map(|f| {
                    let drop = term.len() > 1
                        && matches!(f.kind, Kind::Factor(_))
                        && !has_main_effect(terms, f);
                    Factor {
                        kind: if drop {
                            Kind::Factor(Base::NoBase)
                        } else {
                            f.kind
                        },
                        ..f.clone()
                    }
                })
                .collect()
        })
        .collect()
}

pub fn expand(
    terms: &[Term],
    vars: &HashMap<String, Vec<f64>>,
    ts: Option<&TsSet>,
) -> Result<Design, FvError> {
    let terms = &unbased(terms)[..];
    let resolved = terms
        .iter()
        .map(|t| {
            t.iter()
                .map(|f| resolve(f, vars, ts))
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let n = resolved.first().and_then(|t| t.first()).map_or(0, Vec::len);
    if resolved.iter().flatten().any(|v| v.len() != n) {
        return Err(FvError::LengthMismatch);
    }
    let sample: Vec<bool> = (0..n)
        .map(|i| resolved.iter().flatten().all(|v| !v[i].is_nan()))
        .collect();
    let mut seen = HashSet::new();
    let mut columns = Vec::new();
    for (term, values) in terms.iter().zip(&resolved) {
        let options = term
            .iter()
            .zip(values)
            .map(|(f, v)| pieces(f, v, &sample, term.len() == 1))
            .collect::<Result<Vec<_>, _>>()?;
        columns.extend(
            product(options)
                .into_iter()
                .filter(|c| seen.insert(c.name.clone())),
        );
    }
    Ok(Design { columns, sample })
}
