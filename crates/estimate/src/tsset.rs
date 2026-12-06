use opendo_commands::{resolve_names, DataState, StataCommand};
use opendo_lang::{Command, Context, StataError};

use crate::regress::numeric_column;
use crate::table::fit_g;
use crate::TsSet;

pub(crate) const PANEL_CHAR: &str = "_TSpanel";
pub(crate) const TIME_CHAR: &str = "_TStvar";

pub(crate) struct Tsset;

fn values(state: &DataState, name: &str) -> Result<Vec<f64>, StataError> {
    Ok(numeric_column(&state.data, name)?
        .iter()
        .map(|v| v.unwrap_or(f64::NAN))
        .collect())
}

impl StataCommand<DataState> for Tsset {
    fn name(&self) -> &'static str {
        "tsset"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "[panelvar] timevar"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let names = resolve_names(&command.arguments, &state.data)?;
        let (panel, time) = match names.as_slice() {
            [time] => (None, time),
            [panel, time] => (Some(panel), time),
            [] => return Err(StataError::new(100, "varlist required")),
            _ => return Err(StataError::new(103, "too many variables specified")),
        };
        let times = values(state, time)?;
        let panels = panel.map(|name| values(state, name)).transpose()?;
        TsSet::new(&times, panels.as_deref(), 1.0)
            .map_err(|e| StataError::new(e.r_code() as i32, e.to_string()))?;
        let observed = times.iter().copied().filter(|v| v.is_finite());
        let low = observed.clone().fold(f64::INFINITY, f64::min);
        let high = observed.fold(f64::NEG_INFINITY, f64::max);
        state
            .data
            .set_char(PANEL_CHAR, panel.cloned().unwrap_or_default());
        state.data.set_char(TIME_CHAR, time.clone());
        if let Some(panel) = panel {
            state.print(&format!("       panel variable:  {panel}"));
        }
        state.print(&format!(
            "        time variable:  {time}, {} to {}",
            fit_g(low, 9),
            fit_g(high, 9)
        ));
        state.print("                delta:  1 unit");
        Ok(())
    }
}
