//! Parquet datasets (D1494), behind the `parquet` feature: each row's columns in schema order,
//! as JSON. Snappy pages only; a file with another codec is refused with help.

use super::formats::Row;

/// What to do with a split vc cannot read as Parquet.
const EXPORT: &str = "export the split as JSON Lines (`datasets`' `to_json`, or `duckdb -c \"COPY (FROM 'x.parquet') \
                      TO 'x.jsonl'\"`)";

/// The rows of a Parquet file.
#[cfg(feature = "parquet")]
pub fn read(bytes: &[u8]) -> Result<Vec<Row>, String> {
    use parquet::file::reader::{FileReader, SerializedFileReader};

    let unread = |error: parquet::errors::ParquetError| format!("cannot read it as Parquet: {error}; {EXPORT}");
    let reader = SerializedFileReader::new(bytes::Bytes::copy_from_slice(bytes)).map_err(unread)?;
    let row = |row: parquet::record::Row| -> Row {
        row.get_column_iter().map(|(name, field)| (name.clone(), field.to_json_value())).collect()
    };
    reader.get_row_iter(None).map_err(unread)?.map(|found| found.map(row).map_err(unread)).collect()
}

/// Refused: this `vc` was built without Parquet.
#[cfg(not(feature = "parquet"))]
pub fn read(_: &[u8]) -> Result<Vec<Row>, String> {
    Err(format!("this vc was built without Parquet; {EXPORT}"))
}
