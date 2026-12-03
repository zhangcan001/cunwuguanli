use super::{sql_error, Field, Mapping, Result, Target};
use base64::{engine::general_purpose::STANDARD, Engine};
use calamine::{Data, Dimensions, Reader, Sheet, SheetType, Xls, Xlsx};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io::Cursor};
use zeroize::Zeroizing;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_EXPANDED: u64 = 48 * 1024 * 1024;
const MAX_DATA_ROWS: usize = 10_000;
const MAX_SOURCE_ROW: u32 = 10_256;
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
    pub(crate) fn source_text(&self) -> &str {
        match self {
            Self::Text(value) => value,
            Self::Number(value) | Self::Date(value) => value,
            Self::Unsupported => "[公式或无法读取]",
            Self::Empty => "",
        }
    }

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
            Self::Text(value)
                if super::validation::scientific(value.trim())
                    && matches!(
                        field.key,
                        "archive_no" | "household_no" | "id_number" | "phone"
                    ) =>
            {
                Err(format!(
                    "{}疑似科学计数法，无法还原原编号。请用原始文本重导。",
                    field.label
                ))
            }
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
    pub header: HeaderRange,
    pub needs_header_confirmation: bool,
    pub skipped_rows: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HeaderRange {
    pub start: u32,
    pub end: u32,
}

struct RawTable {
    rows: BTreeMap<u32, Vec<Cell>>,
    merges: Vec<Dimensions>,
}

fn normalized(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(u32::from(c) - 0xfee0).unwrap(),
            _ => c,
        })
        .filter(|c| !c.is_whitespace() && !matches!(*c, '_' | '-' | '\u{feff}'))
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn field_names(key: &str, label: &str, aliases: &[&str]) -> Vec<String> {
    let extra: &[&str] = match key {
        "resident_id" => &["村民档案编号", "个人档案编号"],
        "household_id" => &["家庭档案编号", "户编号"],
        "voucher_no" => &["凭证号", "凭证编号"],
        "notes" => &["备注", "备注说明"],
        _ => &[],
    };
    [key, label]
        .into_iter()
        .chain(aliases.iter().copied())
        .chain(extra.iter().copied())
        .map(normalized)
        .collect()
}

pub(crate) fn suggest(headers: &[String], fields: &[(&str, Vec<String>)]) -> Mapping {
    let choices: Vec<Vec<String>> = headers
        .iter()
        .map(|name| {
            let parts: Vec<_> = name.split(" / ").map(normalized).collect();
            let mut candidates = vec![parts.concat()];
            if let Some(last) = parts.last() {
                if !last.is_empty() {
                    candidates.push(last.clone());
                }
            }
            candidates.retain(|name| !name.is_empty());
            candidates
        })
        .collect();
    let mut resolved = Mapping::new();
    let mut reviewed = Vec::new();
    for (field, aliases) in fields {
        let matches: Vec<_> = choices
            .iter()
            .enumerate()
            .filter(|(_, headers)| headers.iter().any(|name| aliases.contains(name)))
            .map(|(i, _)| i)
            .collect();
        reviewed.push((*field, matches));
    }
    for (field, matches) in &reviewed {
        if let [column] = matches.as_slice() {
            if reviewed
                .iter()
                .filter(|(_, other)| other.contains(column))
                .count()
                == 1
            {
                resolved.insert((*field).into(), *column);
            }
        }
    }
    resolved
}

fn header_at(
    raw: &RawTable,
    range: HeaderRange,
    width: usize,
    relevant: &[Dimensions],
) -> Vec<String> {
    (0..width)
        .map(|col| {
            let mut parts = Vec::new();
            for row in range.start..=range.end {
                let at = (row - 1, col as u32);
                let actual = relevant
                    .iter()
                    .find(|region| {
                        region.start.0 >= range.start - 1
                            && region.end.0 < range.end
                            && at.0 >= region.start.0
                            && at.0 <= region.end.0
                            && at.1 >= region.start.1
                            && at.1 <= region.end.1
                    })
                    .map_or(at, |region| region.start);
                let label = match raw
                    .rows
                    .get(&(actual.0 + 1))
                    .and_then(|line| line.get(actual.1 as usize))
                {
                    Some(Cell::Text(text))
                        if text.chars().count() <= 100 && !text.chars().any(char::is_control) =>
                    {
                        text.trim()
                    }
                    _ => "",
                };
                if !label.is_empty() && parts.last().copied() != Some(label) {
                    parts.push(label);
                }
            }
            parts.join(" / ")
        })
        .collect()
}

fn summary(cells: &[Cell]) -> bool {
    let mut words = cells.iter().filter(|cell| !cell.blank());
    let Some(first) = words.next() else {
        return false;
    };
    let label = match first {
        Cell::Text(text) => text.trim(),
        _ => return false,
    };
    let tag = normalized(label).trim_end_matches(':').to_owned();
    if matches!(tag.as_str(), "合计" | "小计" | "总计" | "汇总") {
        // Only recognize explicit tally labels, not fragments such as “合计组” or personal names.
        return words.all(|cell| match cell {
            Cell::Number(_) | Cell::Unsupported => true,
            Cell::Text(text) => text.trim().parse::<f64>().is_ok(),
            _ => false,
        });
    }
    (tag == "说明" || tag == "备注" || tag.starts_with("说明:") || tag.starts_with("备注:"))
        && words.next().is_none()
}

fn select_header(
    raw: RawTable,
    fields: &[(&str, Vec<String>)],
    manual: Option<HeaderRange>,
) -> Result<Table> {
    let (&first, _) = raw.rows.first_key_value().ok_or("工作表为空。")?;
    let width = raw.rows.values().map(Vec::len).max().unwrap_or(0);
    let merge_limit = 512;
    let (header, needs_header_confirmation) = if let Some(range) = manual {
        if range.start == 0
            || range.end < range.start
            || range.end - range.start >= 4
            || !raw.rows.contains_key(&range.start)
            || !raw.rows.contains_key(&range.end)
        {
            return Err("请选择有效的 1 至 4 行表头，起止行必须非空。".into());
        }
        (range, false)
    } else {
        let relevant: Vec<_> = raw
            .merges
            .iter()
            .filter(|m| m.start.0 < 100 && m.start.1 < MAX_COLUMNS)
            .take(merge_limit)
            .copied()
            .collect();
        let mut candidates = Vec::new();
        for &start in raw.rows.keys().take(32).take_while(|row| **row <= 100) {
            for end in start..=(start + 2) {
                if !raw.rows.contains_key(&end) {
                    continue;
                }
                if end > start
                    && !relevant.iter().any(|m| {
                        m.start.0 >= start - 1 && m.end.0 == end - 1 && m.end.0 > m.start.0
                    })
                {
                    continue;
                }
                let range = HeaderRange { start, end };
                let names = header_at(&raw, range, width, &relevant);
                let found = suggest(&names, fields).len();
                if found != 0 {
                    candidates.push((found, end - start, start, range));
                }
            }
        }
        candidates
            .sort_by_key(|(found, height, start, _)| (std::cmp::Reverse(*found), *height, *start));
        match candidates.first() {
            Some(&(score, _, _, range)) => {
                let tied = candidates.iter().skip(1).any(|(s, _, _, other)| {
                    *s == score && (other.end != range.end || other.start != range.start)
                });
                (range, tied || (score < 2 && range.start != first))
            }
            None => (
                HeaderRange {
                    start: first,
                    end: first,
                },
                true,
            ),
        }
    };
    let relevant: Vec<_> = raw
        .merges
        .iter()
        .filter(|m| m.start.0 >= header.start - 1 && m.end.0 < header.end)
        .take(merge_limit + 1)
        .copied()
        .collect();
    if relevant.len() > merge_limit {
        return Err("表头合并区域过多，请简化表头。".into());
    }
    let headers = header_at(&raw, header, width, &relevant);
    let mut skipped_rows = 0;
    let rows: Vec<_> = raw
        .rows
        .into_iter()
        .filter(|(row, cells)| {
            if *row <= header.end {
                return false;
            }
            if summary(cells) {
                skipped_rows += 1;
                return false;
            }
            true
        })
        .collect();
    if rows.len() > MAX_DATA_ROWS {
        return Err("最多处理 10,000 条数据；请按实际业务组拆分。".into());
    }
    Ok(Table {
        headers,
        rows,
        header,
        needs_header_confirmation,
        skipped_rows,
    })
}

fn check_bounds(row: u32, column: u32) -> Result<()> {
    if row >= MAX_SOURCE_ROW || column >= MAX_COLUMNS {
        return Err("单张表最多 10,000 个数据行及 80 列；原表行跨度不得超过 10,256。".into());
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

    pub fn worksheet(
        &self,
        sheet: &str,
        fields: &[(&str, Vec<String>)],
        range: Option<HeaderRange>,
    ) -> Result<Table> {
        select_header(self.read_sheet(sheet)?, fields, range)
    }

    fn read_sheet(&self, sheet: &str) -> Result<RawTable> {
        fn read_legacy(mut book: Xls<Cursor<&[u8]>>, sheet: &str) -> Result<RawTable> {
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
            let merges = book
                .merge_cells_by_sheet_name(sheet)
                .map_err(|_| "无法读取 XLS 合并表头。")?;
            Ok(RawTable { rows, merges })
        }
        let bytes = Cursor::new(self.bytes.as_slice());
        match self.format {
            Format::Csv if sheet == CSV_SHEET => {
                let mut reader = csv::ReaderBuilder::new()
                    .has_headers(false)
                    .flexible(true)
                    .from_reader(bytes);
                let mut rows = BTreeMap::new();
                let mut cursor = 0;
                let mut line = 1u32;
                for (index, record) in reader.records().enumerate() {
                    let record = record.map_err(|_| "CSV 行无法读取。")?;
                    let width = record.len() as u32;
                    check_bounds(index as u32, width.saturating_sub(1))?;
                    // csv::Position can point before ignored empty lines. Count from
                    // the physical byte offset, skipping only newline bytes before the record.
                    let mut offset = record.position().map_or(cursor, |p| p.byte() as usize);
                    while matches!(self.bytes.get(offset), Some(b'\r' | b'\n')) {
                        offset += 1;
                    }
                    while cursor < offset {
                        if self.bytes[cursor] == b'\n'
                            || (self.bytes[cursor] == b'\r'
                                && self.bytes.get(cursor + 1) != Some(&b'\n'))
                        {
                            line += 1;
                        }
                        cursor += 1;
                    }
                    let row = line;
                    check_bounds(row - 1, width.saturating_sub(1))?;
                    for (column, field) in record.iter().enumerate() {
                        // Bounds were checked using the record count, not the physical line count.
                        if !field.trim().is_empty() {
                            let cells = rows.entry(row).or_insert_with(Vec::new);
                            cells.resize_with(column + 1, Cell::default);
                            cells[column] = Cell::Text(Zeroizing::new(field.to_owned()));
                        }
                    }
                }
                Ok(RawTable {
                    rows,
                    merges: Vec::new(),
                })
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
                drop(reader);
                let merges = book
                    .merge_cells_by_sheet_name(sheet)
                    .map_err(|_| "无法读取 XLSX 合并表头。")?;
                Ok(RawTable { rows, merges })
            }
            Format::Xls => read_legacy(Xls::new(bytes).map_err(|_| "XLS 工作簿无法读取。")?, sheet),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Headers {
    headers: Vec<String>,
    mapping: Mapping,
    header: HeaderRange,
    needs_header_confirmation: bool,
    skipped_rows: usize,
    fields: Vec<(&'static str, &'static str)>,
    suggestions: BTreeMap<String, Vec<usize>>,
}

pub(super) fn population_fields(target: Target) -> Vec<(&'static str, Vec<String>)> {
    target
        .fields()
        .iter()
        .map(|field| {
            (
                field.key,
                field_names(field.key, field.label, field.aliases),
            )
        })
        .collect()
}

pub(crate) fn headers(
    table: Table,
    names: &[(&str, Vec<String>)],
    fields: Vec<(&'static str, &'static str)>,
) -> Headers {
    let mapping = suggest(&table.headers, names);
    let used: std::collections::BTreeSet<_> = mapping.values().copied().collect();
    let mut suggestions = BTreeMap::new();
    for (field, aliases) in names
        .iter()
        .filter(|(field, _)| !mapping.contains_key(*field))
    {
        let options: Vec<_> = table
            .headers
            .iter()
            .enumerate()
            .filter(|(column, head)| {
                if used.contains(column) {
                    return false;
                }
                let name = normalized(head.rsplit(" / ").next().unwrap_or(head));
                let size = name.chars().count();
                aliases.iter().any(|alias| {
                    let length = alias.chars().count();
                    length.min(size) >= 4
                        && length.abs_diff(size) <= 8
                        && (name.contains(alias) || alias.contains(&name))
                })
            })
            .map(|(i, _)| i)
            .collect();
        if !options.is_empty() {
            suggestions.insert((*field).into(), options);
        }
    }
    Headers {
        headers: table.headers,
        mapping,
        header: table.header,
        needs_header_confirmation: table.needs_header_confirmation,
        skipped_rows: table.skipped_rows,
        fields,
        suggestions,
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

pub(crate) fn templates(conn: &rusqlite::Connection, module: &str) -> Result<Vec<Template>> {
    let mut stmt = conn
        .prepare(
            "SELECT name,source_headers_json,mapping_json FROM import_field_mappings
        WHERE module=?1 AND deleted_at IS NULL ORDER BY name",
        )
        .map_err(sql_error)?;
    let rows = stmt
        .query_map([module], |row| {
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
