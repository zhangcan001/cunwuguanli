use super::{sql_error, Field, Mapping, Result, Target};
use base64::{engine::general_purpose::STANDARD, Engine};
use calamine::{Data, Reader, Sheet, SheetType, Xls, Xlsx};
use serde::Serialize;
use std::{collections::BTreeMap, io::Cursor};
use zeroize::Zeroizing;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_EXPANDED: u64 = 48 * 1024 * 1024;
const MAX_ROWS: u32 = 5000;
const MAX_COLUMNS: u32 = 80;
const MAX_SHEETS: usize = 64;
const CSV_SHEET: &str = "CSV";

pub(crate) struct Source {
    pub name: String,
    bytes: Zeroizing<Vec<u8>>,
    format: Format,
}

enum Format {
    Csv,
    Xlsx,
    Xls,
}

#[derive(Default)]
pub(crate) enum Cell {
    #[default]
    Empty,
    Text(Zeroizing<String>),
    Number(String),
    Date(String),
    Unsupported,
}

impl From<&Data> for Cell {
    fn from(data: &Data) -> Self {
        match data {
            Data::Empty => Self::Empty,
            Data::String(value) => Self::Text(Zeroizing::new(value.clone())),
            Data::Int(value) => Self::Number(value.to_string()),
            Data::Float(value) if value.is_finite() => Self::Number(value.to_string()),
            Data::DateTime(value) if value.is_datetime() => {
                let (y, m, d, _, _, _, _) = value.to_ymd_hms_milli();
                Self::Date(format!("{y:04}-{m:02}-{d:02}"))
            }
            Data::DateTimeIso(value) if value.len() == 10 => Self::Date(value.clone()),
            _ => Self::Unsupported,
        }
    }
}

impl Cell {
    fn blank(&self) -> bool {
        matches!(self, Self::Empty) || matches!(self, Self::Text(text) if text.trim().is_empty())
    }

    pub(crate) fn plain(&self) -> Result<Option<(&str, bool)>> {
        match self {
            Self::Text(value) => Ok(Some((value.trim(), true)).filter(|(v, _)| !v.is_empty())),
            Self::Number(value) | Self::Date(value) => Ok(Some((value, false))),
            Self::Empty => Ok(None),
            Self::Unsupported => Err("有公式、错误值或不支持的单元格类型。".into()),
        }
    }

    pub(super) fn value(&self, field: &Field) -> Result<Option<&str>> {
        match self {
            Self::Empty => Ok(None),
            Self::Text(value) => Ok(Some(value.trim()).filter(|v| !v.is_empty())),
            Self::Date(value) if field.key == "birth_date" => Ok(Some(value)),
            Self::Number(_)
                if matches!(
                    field.key,
                    "archive_no" | "household_no" | "id_number" | "phone"
                ) =>
            {
                Err(format!(
                    "{}须为文本，避免数字精度或前导零丢失。",
                    field.label
                ))
            }
            Self::Number(value) if !field.required && field.key != "birth_date" => Ok(Some(value)),
            _ => Err(format!(
                "{}包含公式、错误值或不支持的单元格类型。",
                field.label
            )),
        }
    }
}

pub(crate) struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<(u32, Vec<Cell>)>,
}

fn table(mut by_row: BTreeMap<u32, Vec<Cell>>) -> Result<Table> {
    let (_, header) = by_row.pop_first().ok_or("工作表为空。")?;
    let width = by_row
        .values()
        .map(Vec::len)
        .max()
        .unwrap_or(0)
        .max(header.len());
    let mut headers = Vec::with_capacity(width);
    for column in 0..width {
        let header = match header.get(column) {
            Some(Cell::Text(text)) if text.chars().count() <= 100 && !text.contains('\0') => {
                text.trim().to_owned()
            }
            Some(Cell::Number(number)) => number.clone(),
            None | Some(Cell::Empty) => String::new(),
            _ => return Err("首个非空行须为表头，每个表头限 100 字，不支持公式。".into()),
        };
        headers.push(header);
    }
    Ok(Table {
        headers,
        rows: by_row.into_iter().collect(),
    })
}

fn check_bounds(row: u32, column: u32) -> Result<()> {
    if row > MAX_ROWS || column >= MAX_COLUMNS {
        return Err("单张表最多 5,000 个数据行及 80 列，请拆分文件。".into());
    }
    Ok(())
}

fn add_cell(
    by_row: &mut BTreeMap<u32, Vec<Cell>>,
    (row, column): (u32, u32),
    cell: Cell,
) -> Result<()> {
    if cell.blank() {
        return Ok(());
    }
    check_bounds(row, column)?;
    let cells = by_row.entry(row + 1).or_default();
    let index = column as usize;
    if index >= cells.len() {
        cells.resize_with(index + 1, Cell::default);
    }
    cells[index] = cell;
    Ok(())
}

fn validate_sheet(sheets: &[Sheet], name: &str) -> Result<()> {
    if sheets.len() > MAX_SHEETS
        || !sheets
            .iter()
            .any(|entry| entry.typ == SheetType::WorkSheet && entry.name == name)
    {
        return Err("工作表不存在或工作簿超过 64 张。".into());
    }
    Ok(())
}

impl Source {
    pub fn new(name: String, data: String) -> Result<Self> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 200 || name.contains(['/', '\\', ':', '\0']) {
            return Err("来源文件名无效。".into());
        }
        let format = match name
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .as_deref()
        {
            Some("csv") => Format::Csv,
            Some("xlsx") => Format::Xlsx,
            Some("xls") => Format::Xls,
            _ => return Err("请选择 XLSX、XLS 或 UTF-8 CSV。".into()),
        };
        let data = Zeroizing::new(data);
        if data.is_empty() || data.len() > MAX_BYTES.div_ceil(3) * 4 {
            return Err("单个文件上限为 8 MiB。".into());
        }
        let bytes = Zeroizing::new(
            STANDARD
                .decode(data.as_bytes())
                .map_err(|_| "无法读取选中的文件。")?,
        );
        if bytes.len() > MAX_BYTES {
            return Err("单个文件上限为 8 MiB。".into());
        }
        if matches!(format, Format::Xlsx) {
            let mut archive = zip::ZipArchive::new(Cursor::new(bytes.as_slice()))
                .map_err(|_| "XLSX 文件无法读取。")?;
            if archive.len() > 1024 {
                return Err("XLSX 文件包含过多部件。".into());
            }
            let mut size = 0u64;
            for index in 0..archive.len() {
                let entry = archive
                    .by_index_raw(index)
                    .map_err(|_| "XLSX 文件无法读取。")?;
                size = size.saturating_add(entry.size());
                if size > MAX_EXPANDED {
                    return Err("XLSX 解包后的内容超过 48 MiB，请拆分文件。".into());
                }
            }
        }
        if matches!(format, Format::Csv) && std::str::from_utf8(&bytes).is_err() {
            return Err("CSV 须为 UTF-8 编码，请另存为 CSV UTF-8 后重试。".into());
        }
        Ok(Self {
            name: name.into(),
            bytes,
            format,
        })
    }

    pub fn digest(&self) -> String {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(&self.bytes))
    }

    pub fn sheets(&self) -> Result<Vec<String>> {
        fn names<'a, R: Reader<Cursor<&'a [u8]>>>(book: R) -> Result<Vec<String>> {
            let sheets = book.sheets_metadata();
            if sheets.len() > MAX_SHEETS {
                return Err("每个工作簿最多 64 张工作表。".into());
            }
            let names: Vec<_> = sheets
                .iter()
                .filter(|sheet| sheet.typ == SheetType::WorkSheet)
                .map(|sheet| sheet.name.clone())
                .collect();
            if names.is_empty() {
                return Err("工作簿没有可用工作表。".into());
            }
            Ok(names)
        }
        let bytes = Cursor::new(self.bytes.as_slice());
        match self.format {
            Format::Csv => Ok(vec![CSV_SHEET.into()]),
            Format::Xlsx => names(Xlsx::new(bytes).map_err(|_| "XLSX 工作簿无法读取。")?),
            Format::Xls => names(Xls::new(bytes).map_err(|_| "XLS 工作簿无法读取。")?),
        }
    }

    pub fn worksheet(&self, sheet: &str) -> Result<Table> {
        fn read_legacy(mut book: Xls<Cursor<&[u8]>>, sheet: &str) -> Result<Table> {
            validate_sheet(book.sheets_metadata(), sheet)?;
            let data = book
                .worksheet_range(sheet)
                .map_err(|_| "工作表无法读取或超出可读取范围。")?;
            let formulas = book
                .worksheet_formula(sheet)
                .map_err(|_| "无法检查工作表公式。")?;
            let mut rows = BTreeMap::new();
            if let Some((top, left)) = data.start() {
                let (bottom, right) = data.end().unwrap();
                check_bounds(bottom, right)?;
                for (row, column, value) in data.used_cells() {
                    add_cell(
                        &mut rows,
                        (top + row as u32, left + column as u32),
                        Cell::from(value),
                    )?;
                }
            }
            if let Some((top, left)) = formulas.start() {
                let (bottom, right) = formulas.end().unwrap();
                check_bounds(bottom, right)?;
                for (row, column, _) in formulas.used_cells() {
                    add_cell(
                        &mut rows,
                        (top + row as u32, left + column as u32),
                        Cell::Unsupported,
                    )?;
                }
            }
            table(rows)
        }
        let bytes = Cursor::new(self.bytes.as_slice());
        match self.format {
            Format::Csv if sheet == CSV_SHEET => {
                let mut reader = csv::ReaderBuilder::new()
                    .has_headers(false)
                    .flexible(true)
                    .from_reader(bytes);
                let mut rows = BTreeMap::new();
                for (index, record) in reader.records().enumerate() {
                    let record = record.map_err(|_| "CSV 行无法读取。")?;
                    let width = record.len() as u32;
                    check_bounds(index as u32, width.saturating_sub(1))?;
                    let row = record
                        .position()
                        .map_or(index as u32, |p| p.line() as u32 - 1);
                    for (column, field) in record.iter().enumerate() {
                        // Bounds were checked using the record count, not the physical line count.
                        if !field.trim().is_empty() {
                            let cells = rows.entry(row + 1).or_insert_with(Vec::new);
                            cells.resize_with(column + 1, Cell::default);
                            cells[column] = Cell::Text(Zeroizing::new(field.to_owned()));
                        }
                    }
                }
                table(rows)
            }
            Format::Csv => Err("CSV 只包含一张表。".into()),
            Format::Xlsx => {
                let mut book = Xlsx::new(bytes).map_err(|_| "XLSX 工作簿无法读取。")?;
                validate_sheet(book.sheets_metadata(), sheet)?;
                let mut reader = book
                    .worksheet_cells_reader(sheet)
                    .map_err(|_| "工作表无法读取。")?;
                let mut rows = BTreeMap::new();
                // Check occupied cells while streaming. A sparse sheet can otherwise allocate a huge dense range.
                while let Some(record) = reader
                    .next_cell_with_formula()
                    .map_err(|_| "工作表单元格无法读取。")?
                {
                    let cell = if record.formula.is_some() {
                        Cell::Unsupported
                    } else {
                        Cell::from(&Data::from(record.value))
                    };
                    add_cell(&mut rows, record.pos, cell)?;
                }
                table(rows)
            }
            Format::Xls => read_legacy(Xls::new(bytes).map_err(|_| "XLS 工作簿无法读取。")?, sheet),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Headers {
    pub headers: Vec<String>,
    pub mapping: Mapping,
}

pub(super) fn headers(target: Target, table: Table) -> Headers {
    fn normalize(s: &str) -> String {
        s.chars()
            .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
            .flat_map(char::to_lowercase)
            .collect()
    }
    let names: Vec<_> = table.headers.iter().map(|name| normalize(name)).collect();
    let mut mapping = Mapping::new();
    for field in target.fields() {
        let aliases: Vec<_> = std::iter::once(field.key)
            .chain(std::iter::once(field.label))
            .chain(field.aliases.iter().copied())
            .map(normalize)
            .collect();
        let mut positions = names
            .iter()
            .enumerate()
            .filter(|(_, header)| aliases.contains(header));
        if let Some((pos, _)) = positions.next().filter(|_| positions.next().is_none()) {
            mapping.insert(field.key.into(), pos);
        }
    }
    Headers {
        headers: table.headers,
        mapping,
    }
}

pub(super) fn validate_mapping(
    target: Target,
    headers: &[String],
    mapping: &Mapping,
) -> Result<()> {
    let mut used = std::collections::BTreeSet::new();
    for (field, &column) in mapping {
        if column >= headers.len()
            || !target.fields().iter().any(|entry| entry.key == field)
            || !used.insert(column)
        {
            return Err("字段映射无效，每个来源列只能映射一次。".into());
        }
    }
    for field in target.fields().iter().filter(|field| field.required) {
        if !mapping.contains_key(field.key) {
            return Err(format!("请映射{}。", field.label));
        }
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Template {
    name: String,
    headers: Vec<String>,
    mapping: Mapping,
}

pub(super) fn templates(conn: &rusqlite::Connection, target: Target) -> Result<Vec<Template>> {
    let mut stmt = conn
        .prepare(
            "SELECT name,source_headers_json,mapping_json FROM import_field_mappings
        WHERE module=?1 AND deleted_at IS NULL ORDER BY name",
        )
        .map_err(sql_error)?;
    let rows = stmt
        .query_map([target.table()], |row| {
            Ok((
                row.get(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(sql_error)?;
    rows.map(|row| {
        let (name, headers, mapping) = row.map_err(sql_error)?;
        Ok(Template {
            name,
            headers: serde_json::from_str(&headers).map_err(|_| "映射模板无法读取。")?,
            mapping: serde_json::from_str(&mapping).map_err(|_| "映射模板无法读取。")?,
        })
    })
    .collect()
}
