use std::fs::File;
use std::io::Write;
use std::sync::Arc;

use arrow_array::{Array, ArrayRef, RecordBatch, StringArray};
use arrow_cast::cast;
use arrow_schema::{DataType, Field, Schema};
use arrow_select::concat::concat_batches;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ArrowWriter;

use crate::csv_io::{string_column, usable_names};
use crate::dataset::Dataset;
use crate::io_error::IoError;
use crate::storage::StorageType;

pub fn read_parquet(file: File) -> Result<Dataset, IoError> {
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let schema = builder.schema().clone();
    let batches = builder.build()?.collect::<Result<Vec<_>, _>>()?;
    let batch = concat_batches(&schema, &batches)?;
    let raw = schema.fields().iter().map(|f| f.name().clone()).collect();
    let mut dataset = Dataset::with_observations(batch.num_rows());
    for (name, column) in usable_names(raw).iter().zip(batch.columns()) {
        let (storage, array) = stata_column(name, column)?;
        dataset.add_variable(name, storage, array)?;
    }
    Ok(dataset)
}

pub fn write_parquet<W: Write + Send>(writer: W, dataset: &Dataset) -> Result<(), IoError> {
    let fields: Vec<Field> = dataset
        .variables()
        .iter()
        .map(|v| Field::new(v.name(), v.storage_type().arrow_type(), true))
        .collect();
    let columns = dataset
        .variable_names()
        .map(|name| dataset.column(name).cloned())
        .collect::<Result<Vec<_>, _>>()?;
    let options = arrow_array::RecordBatchOptions::new().with_row_count(Some(dataset.n_obs()));
    let schema = Arc::new(Schema::new(fields));
    let batch = RecordBatch::try_new_with_options(schema.clone(), columns, &options)?;
    let mut parquet = ArrowWriter::try_new(writer, schema, None)?;
    parquet.write(&batch)?;
    parquet.close()?;
    Ok(())
}

fn stata_column(name: &str, column: &ArrayRef) -> Result<(StorageType, ArrayRef), IoError> {
    let (storage, target) = match column.data_type() {
        DataType::Int8 => (StorageType::Byte, DataType::Int8),
        DataType::Boolean => (StorageType::Byte, DataType::Int8),
        DataType::Int16 => (StorageType::Int, DataType::Int16),
        DataType::Int32 => (StorageType::Long, DataType::Int32),
        DataType::Float32 | DataType::Float16 => (StorageType::Float, DataType::Float32),
        DataType::Float64
        | DataType::Int64
        | DataType::UInt8
        | DataType::UInt16
        | DataType::UInt32
        | DataType::UInt64 => (StorageType::Double, DataType::Float64),
        DataType::Utf8 | DataType::LargeUtf8 => return string_array(column),
        other => {
            return Err(IoError::UnsupportedColumn {
                name: name.to_string(),
                data_type: other.to_string(),
            })
        }
    };
    Ok((storage, cast(column, &target)?))
}

fn string_array(column: &ArrayRef) -> Result<(StorageType, ArrayRef), IoError> {
    let utf8 = cast(column, &DataType::Utf8)?;
    let texts = utf8.as_any().downcast_ref::<StringArray>();
    let texts = texts.map(|array| array.iter().map(|text| text.unwrap_or("")).collect());
    Ok(string_column(texts.unwrap_or_default()))
}
