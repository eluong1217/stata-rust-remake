use std::io::Write;

use crate::data::{
    Missing, Value, BYTE_MISSING, DOUBLE_MISSING_BITS, DOUBLE_STEP, FLOAT_MISSING_BITS, FLOAT_STEP,
    INT_MISSING, LONG_MISSING,
};
use crate::dataset::DtaFile;
use crate::error::DtaError;
use crate::header::{ByteOrder, Release};
use crate::labels::ValueLabelTable;
use crate::metadata::{
    VarType, Variable, TAGGED_BYTE, TAGGED_DOUBLE, TAGGED_FLOAT, TAGGED_INT, TAGGED_LONG,
    TAGGED_STRL,
};

const MAP_ENTRY_COUNT: usize = 14;
const TIMESTAMP_LEN: usize = 17;
const LABEL_NAME_PADDING: [u8; 3] = [0; 3];
const GSO_BINARY: u8 = 129;
const GSO_TEXT: u8 = 130;

struct StrLBlock {
    variable: u32,
    observation: u64,
    kind: u8,
    contents: Vec<u8>,
}

struct Widths {
    name: usize,
    format: usize,
    variable_label: usize,
    dataset_label_max: usize,
    max_str: u16,
}

fn widths(release: Release) -> Widths {
    match release {
        Release::V117 => Widths {
            name: 33,
            format: 49,
            variable_label: 81,
            dataset_label_max: 80,
            max_str: 244,
        },
        _ => Widths {
            name: 129,
            format: 57,
            variable_label: 321,
            dataset_label_max: 320,
            max_str: 2045,
        },
    }
}

struct Output {
    bytes: Vec<u8>,
    order: ByteOrder,
    release: Release,
    widths: Widths,
    map: [u64; MAP_ENTRY_COUNT],
}

pub trait CellSource {
    fn observations(&self) -> usize;

    fn row_width(&self, row: usize) -> usize;

    fn cell(&self, row: usize, column: usize) -> Value;
}

struct Rows<'a>(&'a [Vec<Value>]);

impl CellSource for Rows<'_> {
    fn observations(&self) -> usize {
        self.0.len()
    }

    fn row_width(&self, row: usize) -> usize {
        self.0[row].len()
    }

    fn cell(&self, row: usize, column: usize) -> Value {
        self.0[row][column].clone()
    }
}

pub fn write_dta<W: Write>(writer: &mut W, dta: &DtaFile) -> Result<(), DtaError> {
    write_dta_with(writer, dta, &Rows(&dta.rows))
}

pub fn write_dta_with<W: Write>(
    writer: &mut W,
    dta: &DtaFile,
    source: &dyn CellSource,
) -> Result<(), DtaError> {
    writer.write_all(&encode_dta(dta, source)?)?;
    Ok(())
}

fn encode_dta(dta: &DtaFile, source: &dyn CellSource) -> Result<Vec<u8>, DtaError> {
    if !matches!(dta.release, Release::V117 | Release::V118 | Release::V119) {
        return Err(DtaError::UnsupportedWriteRelease(dta.release.number()));
    }
    let row_bytes: usize = dta
        .variables
        .iter()
        .map(|v| match v.var_type {
            VarType::Byte => 1,
            VarType::Int => 2,
            VarType::Long | VarType::Float => 4,
            VarType::Double | VarType::StrL => 8,
            VarType::Str(width) => usize::from(width),
        })
        .sum();
    let mut out = Output {
        bytes: Vec::with_capacity(
            source
                .observations()
                .saturating_mul(row_bytes)
                .saturating_add(1 << 16),
        ),
        order: dta.byte_order,
        release: dta.release,
        widths: widths(dta.release),
        map: [0; MAP_ENTRY_COUNT],
    };
    out.mark(0);
    out.tag("<stata_dta>");
    out.header(dta, source.observations())?;
    out.mark(1);
    out.tag("<map>");
    let map_at = out.bytes.len();
    out.bytes.resize(map_at + MAP_ENTRY_COUNT * 8, 0);
    out.tag("</map>");
    out.section(2, "variable_types", |out| {
        dta.variables.iter().try_for_each(|v| out.var_type(v))
    })?;
    let widths = widths(dta.release);
    out.fixed_section(3, "varnames", dta, widths.name, |v| &v.name)?;
    out.section(4, "sortlist", |out| out.sort_list(dta))?;
    out.fixed_section(5, "formats", dta, widths.format, |v| &v.format)?;
    out.fixed_section(6, "value_label_names", dta, widths.name, |v| &v.value_label)?;
    out.fixed_section(7, "variable_labels", dta, widths.variable_label, |v| {
        &v.label
    })?;
    out.section(8, "characteristics", |out| out.characteristics(dta))?;
    let mut strls = Vec::new();
    out.section(9, "data", |out| out.data(dta, source, &mut strls))?;
    out.section(10, "strls", |out| {
        strls.iter().for_each(|block| out.strl(block));
        Ok(())
    })?;
    out.section(11, "value_labels", |out| {
        dta.value_labels.iter().try_for_each(|t| out.value_label(t))
    })?;
    out.mark(12);
    out.tag("</stata_dta>");
    out.mark(13);
    let map = out.map;
    for (index, offset) in map.into_iter().enumerate() {
        let encoded = out.encode(&offset.to_be_bytes());
        let at = map_at + index * 8;
        out.bytes[at..at + 8].copy_from_slice(&encoded);
    }
    Ok(out.bytes)
}

fn missing_code(missing: Missing) -> Option<u8> {
    match missing {
        Missing::System => Some(0),
        Missing::Extended(letter @ 'a'..='z') => Some(letter as u8 - b'a' + 1),
        Missing::Extended(_) => None,
    }
}

fn whole_in(value: f64, min: f64, max: f64) -> Option<i64> {
    (value.fract() == 0.0 && value >= min && value <= max).then_some(value as i64)
}

impl Output {
    fn encode(&self, big_endian: &[u8]) -> Vec<u8> {
        let mut bytes = big_endian.to_vec();
        if self.order == ByteOrder::Lsf {
            bytes.reverse();
        }
        bytes
    }

    fn put(&mut self, big_endian: &[u8]) {
        match self.order {
            ByteOrder::Msf => self.bytes.extend_from_slice(big_endian),
            ByteOrder::Lsf => self.bytes.extend(big_endian.iter().rev()),
        }
    }

    fn tag(&mut self, tag: &str) {
        self.bytes.extend_from_slice(tag.as_bytes());
    }

    fn mark(&mut self, index: usize) {
        self.map[index] = self.bytes.len() as u64;
    }

    fn patch_len(&mut self, at: usize) {
        let len = (self.bytes.len() - at - 4) as u32;
        let encoded = self.encode(&len.to_be_bytes());
        self.bytes[at..at + 4].copy_from_slice(&encoded);
    }

    fn text_bytes(&self, text: &str) -> Result<Vec<u8>, DtaError> {
        match self.release {
            Release::V117 => text
                .chars()
                .map(|c| {
                    u8::try_from(u32::from(c))
                        .map_err(|_| DtaError::UnencodableText(text.to_string()))
                })
                .collect(),
            _ => Ok(text.as_bytes().to_vec()),
        }
    }

    fn fixed(&mut self, text: &str, width: usize) -> Result<(), DtaError> {
        let encoded = self.text_bytes(text)?;
        if encoded.len() >= width {
            return Err(DtaError::TextTooLong {
                text: text.to_string(),
                max: width - 1,
            });
        }
        let padding = width - encoded.len();
        self.bytes.extend(encoded);
        self.bytes.resize(self.bytes.len() + padding, 0);
        Ok(())
    }

    fn section(
        &mut self,
        index: usize,
        name: &str,
        body: impl FnOnce(&mut Self) -> Result<(), DtaError>,
    ) -> Result<(), DtaError> {
        self.mark(index);
        self.tag(&format!("<{name}>"));
        body(self)?;
        self.tag(&format!("</{name}>"));
        Ok(())
    }

    fn fixed_section(
        &mut self,
        index: usize,
        name: &str,
        dta: &DtaFile,
        width: usize,
        field: impl Fn(&Variable) -> &String,
    ) -> Result<(), DtaError> {
        self.section(index, name, |out| {
            dta.variables
                .iter()
                .try_for_each(|v| out.fixed(field(v), width))
        })
    }

    fn header(&mut self, dta: &DtaFile, observations: usize) -> Result<(), DtaError> {
        let variables = dta.variables.len();
        self.tag("<header><release>");
        self.tag(&dta.release.number().to_string());
        self.tag("</release><byteorder>");
        self.tag(match self.order {
            ByteOrder::Msf => "MSF",
            ByteOrder::Lsf => "LSF",
        });
        self.tag("</byteorder><K>");
        let too_many = || DtaError::TooManyVariables(variables);
        match self.release {
            Release::V119 => self.put(
                &u32::try_from(variables)
                    .map_err(|_| too_many())?
                    .to_be_bytes(),
            ),
            _ => self.put(
                &u16::try_from(variables)
                    .map_err(|_| too_many())?
                    .to_be_bytes(),
            ),
        }
        self.tag("</K><N>");
        match self.release {
            Release::V117 => self.put(
                &u32::try_from(observations)
                    .map_err(|_| DtaError::TooManyObservations(observations))?
                    .to_be_bytes(),
            ),
            _ => self.put(&(observations as u64).to_be_bytes()),
        }
        self.tag("</N><label>");
        let label = self.text_bytes(&dta.dataset_label)?;
        if label.len() > self.widths.dataset_label_max {
            return Err(DtaError::TextTooLong {
                text: dta.dataset_label.clone(),
                max: self.widths.dataset_label_max,
            });
        }
        match self.release {
            Release::V117 => self.bytes.push(label.len() as u8),
            _ => self.put(&(label.len() as u16).to_be_bytes()),
        }
        self.bytes.extend(label);
        self.tag("</label><timestamp>");
        let timestamp = dta.timestamp.as_bytes();
        if !matches!(timestamp.len(), 0 | TIMESTAMP_LEN) {
            return Err(DtaError::InvalidTimestamp(dta.timestamp.clone()));
        }
        self.bytes.push(timestamp.len() as u8);
        self.bytes.extend_from_slice(timestamp);
        self.tag("</timestamp></header>");
        Ok(())
    }

    fn var_type(&mut self, variable: &Variable) -> Result<(), DtaError> {
        let code = match variable.var_type {
            VarType::Byte => TAGGED_BYTE,
            VarType::Int => TAGGED_INT,
            VarType::Long => TAGGED_LONG,
            VarType::Float => TAGGED_FLOAT,
            VarType::Double => TAGGED_DOUBLE,
            VarType::StrL => TAGGED_STRL,
            VarType::Str(width @ 1..) if width <= self.widths.max_str => width,
            VarType::Str(width) => return Err(DtaError::InvalidVariableType(width)),
        };
        self.put(&code.to_be_bytes());
        Ok(())
    }

    fn sort_entry(&mut self, entry: u32) {
        match self.release {
            Release::V119 => self.put(&entry.to_be_bytes()),
            _ => self.put(&(entry as u16).to_be_bytes()),
        }
    }

    fn sort_list(&mut self, dta: &DtaFile) -> Result<(), DtaError> {
        let count = dta.variables.len();
        if dta.sort_order.len() > count {
            return Err(DtaError::TooManyVariables(dta.sort_order.len()));
        }
        for &index in &dta.sort_order {
            let entry = u32::try_from(index + 1).unwrap_or(u32::MAX);
            if index >= count {
                return Err(DtaError::InvalidSortOrder(entry));
            }
            self.sort_entry(entry);
        }
        for _ in dta.sort_order.len()..=count {
            self.sort_entry(0);
        }
        Ok(())
    }

    fn characteristics(&mut self, dta: &DtaFile) -> Result<(), DtaError> {
        for item in &dta.characteristics {
            self.tag("<ch>");
            let at = self.bytes.len();
            self.put(&[0; 4]);
            self.fixed(&item.variable, self.widths.name)?;
            self.fixed(&item.name, self.widths.name)?;
            let text = self.text_bytes(&item.text)?;
            self.bytes.extend(text);
            self.bytes.push(0);
            self.patch_len(at);
            self.tag("</ch>");
        }
        Ok(())
    }

    fn data(
        &mut self,
        dta: &DtaFile,
        source: &dyn CellSource,
        strls: &mut Vec<StrLBlock>,
    ) -> Result<(), DtaError> {
        for observation in 0..source.observations() {
            let width = source.row_width(observation);
            if width != dta.variables.len() {
                return Err(DtaError::RowWidth {
                    observation,
                    found: width,
                });
            }
            for (column, variable) in dta.variables.iter().enumerate() {
                let value = &source.cell(observation, column);
                let invalid = || DtaError::InvalidCell {
                    variable: variable.name.clone(),
                    observation,
                };
                let strl = |kind, contents| StrLBlock {
                    variable: column as u32 + 1,
                    observation: observation as u64 + 1,
                    kind,
                    contents,
                };
                match (variable.var_type, value) {
                    (VarType::StrL, Value::Str(text)) => {
                        strls.push(strl(GSO_TEXT, self.text_bytes(text)?));
                        self.strl_reference(column, observation);
                    }
                    (VarType::StrL, Value::Binary(bytes)) => {
                        strls.push(strl(GSO_BINARY, bytes.clone()));
                        self.strl_reference(column, observation);
                    }
                    (var_type, value) => self.cell(var_type, value).ok_or_else(invalid)?,
                }
            }
        }
        Ok(())
    }

    fn cell(&mut self, var_type: VarType, value: &Value) -> Option<()> {
        match (var_type, value) {
            (VarType::Byte, Value::Number(x)) => self.put(&[whole_in(*x, -127.0, 100.0)? as u8]),
            (VarType::Int, Value::Number(x)) => {
                self.put(&(whole_in(*x, -32767.0, 32740.0)? as i16).to_be_bytes())
            }
            (VarType::Long, Value::Number(x)) => {
                self.put(&(whole_in(*x, -2_147_483_647.0, 2_147_483_620.0)? as i32).to_be_bytes())
            }
            (VarType::Float, Value::Number(x)) => {
                let narrowed = *x as f32;
                let stored = narrowed.is_finite() && narrowed < f32::from_bits(FLOAT_MISSING_BITS);
                stored.then_some(())?;
                self.put(&narrowed.to_bits().to_be_bytes());
            }
            (VarType::Double, Value::Number(x)) => {
                let stored = x.is_finite() && *x < f64::from_bits(DOUBLE_MISSING_BITS);
                stored.then_some(())?;
                self.put(&x.to_bits().to_be_bytes());
            }
            (VarType::Byte, Value::Missing(m)) => {
                self.put(&[(BYTE_MISSING as u8) + missing_code(*m)?])
            }
            (VarType::Int, Value::Missing(m)) => {
                self.put(&(INT_MISSING + i16::from(missing_code(*m)?)).to_be_bytes())
            }
            (VarType::Long, Value::Missing(m)) => {
                self.put(&(LONG_MISSING + i32::from(missing_code(*m)?)).to_be_bytes())
            }
            (VarType::Float, Value::Missing(m)) => self.put(
                &(FLOAT_MISSING_BITS + u32::from(missing_code(*m)?) * FLOAT_STEP).to_be_bytes(),
            ),
            (VarType::Double, Value::Missing(m)) => self.put(
                &(DOUBLE_MISSING_BITS + u64::from(missing_code(*m)?) * DOUBLE_STEP).to_be_bytes(),
            ),
            (VarType::Str(width), Value::Str(text)) => {
                let width = usize::from(width);
                let encoded = self.text_bytes(text).ok()?;
                (encoded.len() <= width).then_some(())?;
                let padding = width - encoded.len();
                self.bytes.extend(encoded);
                self.bytes.resize(self.bytes.len() + padding, 0);
            }
            _ => return None,
        }
        Some(())
    }

    fn strl_reference(&mut self, column: usize, observation: usize) {
        let variable_bytes = match self.release {
            Release::V117 => 4,
            Release::V119 => 3,
            _ => 2,
        };
        let variable = (column as u32 + 1).to_be_bytes();
        let observation = (observation as u64 + 1).to_be_bytes();
        self.put(&variable[4 - variable_bytes..]);
        self.put(&observation[variable_bytes..]);
    }

    fn strl(&mut self, block: &StrLBlock) {
        self.tag("GSO");
        self.put(&block.variable.to_be_bytes());
        match self.release {
            Release::V117 => self.put(&(block.observation as u32).to_be_bytes()),
            _ => self.put(&block.observation.to_be_bytes()),
        }
        self.bytes.push(block.kind);
        let terminator = usize::from(block.kind == GSO_TEXT);
        self.put(&((block.contents.len() + terminator) as u32).to_be_bytes());
        self.bytes.extend_from_slice(&block.contents);
        if terminator == 1 {
            self.bytes.push(0);
        }
    }

    fn value_label(&mut self, table: &ValueLabelTable) -> Result<(), DtaError> {
        self.tag("<lbl>");
        let at = self.bytes.len();
        self.put(&[0; 4]);
        self.fixed(&table.name, self.widths.name)?;
        self.bytes.extend_from_slice(&LABEL_NAME_PADDING);
        let mut text = Vec::new();
        let mut offsets = Vec::new();
        for (_, label) in &table.entries {
            offsets.push(text.len() as u32);
            text.extend(self.text_bytes(label)?);
            text.push(0);
        }
        let table_at = self.bytes.len();
        self.put(&(table.entries.len() as u32).to_be_bytes());
        self.put(&(text.len() as u32).to_be_bytes());
        offsets
            .iter()
            .for_each(|offset| self.put(&offset.to_be_bytes()));
        table
            .entries
            .iter()
            .for_each(|(value, _)| self.put(&value.to_be_bytes()));
        self.bytes.extend(text);
        let len = (self.bytes.len() - table_at) as u32;
        let encoded = self.encode(&len.to_be_bytes());
        self.bytes[at..at + 4].copy_from_slice(&encoded);
        self.tag("</lbl>");
        Ok(())
    }
}
