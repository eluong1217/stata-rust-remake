use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{
    located, run_program, tokenize, ControlError, Failure, Host, Runner, StataError, TempFrame,
};
use crate::control::{split_word, Node, RunError};
use crate::macros::{MacroScope, MacroStore};
use crate::syntax;

const MAX_DEPTH: usize = 50;

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub file: String,
    pub body: Vec<Node>,
    pub rclass: bool,
}

pub(super) fn call_locals(args: &str) -> HashMap<String, String> {
    let mut locals: HashMap<String, String> = tokenize(args)
        .into_iter()
        .enumerate()
        .map(|(index, token)| ((index + 1).to_string(), token))
        .collect();
    if !args.trim().is_empty() {
        locals.insert("0".to_string(), args.trim().to_string());
    }
    locals
}

fn failure(rc: i32, message: impl Into<String>) -> Failure {
    Failure::Command(StataError::new(rc, message))
}

fn set_local(macros: &mut MacroStore, name: &str, value: &str) -> Result<(), Failure> {
    macros
        .set(MacroScope::Local, name, value)
        .map_err(|e| failure(198, e.to_string()))
}

fn local(macros: &MacroStore, name: &str) -> String {
    macros
        .get(MacroScope::Local, name)
        .unwrap_or("")
        .to_string()
}

impl<H: Host> Runner<'_, H> {
    pub(super) fn store_program(
        &mut self,
        file: &str,
        header: &str,
        body: &[Node],
    ) -> Result<(), Failure> {
        let (names, options) = header.split_once(',').unwrap_or((header, ""));
        let (first, rest) = split_word(names);
        let name = if first == "define" {
            split_word(rest).0
        } else {
            first
        };
        if name.is_empty() {
            return Err(failure(198, "invalid syntax"));
        }
        let has_option = |name: &str| options.split_whitespace().any(|word| word == name);
        let replace = has_option("replace");
        if self.programs.contains_key(name) && !replace {
            return Err(failure(110, format!("{name} already defined")));
        }
        let program = Program {
            file: file.to_string(),
            body: body.to_vec(),
            rclass: has_option("rclass"),
        };
        self.programs.insert(name.to_string(), Arc::new(program));
        Ok(())
    }

    pub(super) fn program_command(&mut self, args: &str) -> Result<(), Failure> {
        let (action, names) = split_word(args);
        if action != "drop" {
            return Err(failure(199, format!("program {action} not implemented")));
        }
        for name in names.split_whitespace() {
            if name == "_all" {
                self.programs.clear();
            } else if self.programs.remove(name).is_none() {
                return Err(failure(111, format!("program {name} not found")));
            }
        }
        Ok(())
    }

    pub(super) fn call_program(
        &mut self,
        program: &Program,
        args: &str,
        macros: &mut MacroStore,
    ) -> Result<(), Failure> {
        if self.frames.len() >= MAX_DEPTH {
            return Err(failure(198, "program nested too deeply"));
        }
        let saved = macros.swap_locals(call_locals(args));
        self.frames.push(TempFrame::default());
        let result = run_program(&program.body, macros, self);
        let frame = self.frames.pop().unwrap_or_default();
        self.release(frame, macros);
        macros.swap_locals(saved);
        let result = match result {
            Ok(())
            | Err(RunError::Host {
                error: Failure::Exit,
                ..
            }) => Ok(()),
            other => other,
        };
        if result.is_ok() && program.rclass {
            self.host.return_from_rclass();
        }
        match result {
            Ok(()) => Ok(()),
            Err(RunError::Control(error)) => Err(program_failure(&program.file, error)),
            Err(RunError::Host { line, error }) => match error {
                Failure::Exit => Ok(()),
                Failure::Located(error) => Err(Failure::Located(error)),
                Failure::Command(error) => Err(Failure::Located(located(
                    &program.file,
                    line,
                    error.rc,
                    error.message,
                ))),
            },
        }
    }

    fn release(&mut self, frame: TempFrame, macros: &mut MacroStore) {
        let context = self.context(true);
        for name in frame.variables {
            let _ = self.host.execute(&format!("drop {name}"), macros, context);
        }
        for path in frame.files {
            let _ = std::fs::remove_file(path);
        }
    }

    pub(super) fn call_ado(
        &mut self,
        name: &str,
        args: &str,
        macros: &mut MacroStore,
    ) -> Result<bool, Failure> {
        for directory in self.ado_path.clone() {
            let path = Path::new(&directory).join(format!("{name}.ado"));
            let path = path.to_string_lossy().into_owned();
            let Ok(source) = self.host.read_file(&path) else {
                continue;
            };
            let saved = macros.swap_locals(HashMap::new());
            let loaded = self.source(&path, &source, macros);
            macros.swap_locals(saved);
            loaded.map_err(Failure::Located)?;
            let Some(program) = self.programs.get(name).cloned() else {
                return Err(failure(
                    111,
                    format!("file {path} does not define program {name}"),
                ));
            };
            self.call_program(&program, args, macros)?;
            return Ok(true);
        }
        Ok(false)
    }

    fn temp_name(&mut self) -> String {
        self.temp_counter += 1;
        format!("__{:06}", self.temp_counter)
    }

    fn temp_path(&mut self) -> PathBuf {
        self.temp_counter += 1;
        std::env::temp_dir().join(format!("St{}.{:06}", std::process::id(), self.temp_counter))
    }

    pub(super) fn args_command(
        &mut self,
        args: &str,
        macros: &mut MacroStore,
    ) -> Result<(), Failure> {
        for (index, name) in args.split_whitespace().enumerate() {
            let value = local(macros, &(index + 1).to_string());
            set_local(macros, name, &value)?;
        }
        Ok(())
    }

    pub(super) fn temp_command(
        &mut self,
        kind: &str,
        args: &str,
        macros: &mut MacroStore,
    ) -> Result<(), Failure> {
        for name in args.split_whitespace() {
            let value = if kind == "tempfile" {
                let path = self.temp_path();
                if let Some(frame) = self.frames.last_mut() {
                    frame.files.push(path.clone());
                }
                path.to_string_lossy().into_owned()
            } else {
                let generated = self.temp_name();
                if let (Some(frame), "tempvar") = (self.frames.last_mut(), kind) {
                    frame.variables.push(generated.clone());
                }
                generated
            };
            set_local(macros, name, &value)?;
        }
        Ok(())
    }

    pub(super) fn syntax_command(
        &mut self,
        spec: &str,
        macros: &mut MacroStore,
    ) -> Result<(), Failure> {
        let zero = local(macros, "0");
        let host = &mut *self.host;
        let mut expand = |text: &str| host.expand_varlist(text);
        let locals = syntax::apply(spec, &zero, &mut expand).map_err(Failure::Command)?;
        for (name, value) in locals {
            set_local(macros, &name, &value)?;
        }
        Ok(())
    }

    pub(super) fn marksample_command(
        &mut self,
        args: &str,
        macros: &mut MacroStore,
    ) -> Result<(), Failure> {
        let (name, options) = args.split_once(',').unwrap_or((args, ""));
        let name = name.trim();
        if name.is_empty() {
            return Err(failure(198, "invalid syntax"));
        }
        let novarlist = options.split_whitespace().any(|word| word == "novarlist");
        let marker = self.temp_name();
        if let Some(frame) = self.frames.last_mut() {
            frame.variables.push(marker.clone());
        }
        set_local(macros, name, &marker)?;
        let mut commands = vec![
            format!("generate byte {marker} = 0"),
            format!(
                "replace {marker} = 1 {} {}",
                local(macros, "if"),
                local(macros, "in")
            ),
        ];
        if !novarlist {
            let varlist = local(macros, "varlist");
            commands.extend(
                varlist
                    .split_whitespace()
                    .map(|variable| format!("replace {marker} = 0 if missing({variable})")),
            );
        }
        let context = self.context(true);
        for command in commands {
            self.host
                .execute(&command, macros, context)
                .map_err(Failure::Command)?;
        }
        Ok(())
    }
}

fn program_failure(file: &str, error: ControlError) -> Failure {
    Failure::Located(located(file, error.line(), error.rc(), error.to_string()))
}
