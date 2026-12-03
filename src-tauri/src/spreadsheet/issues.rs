use super::{source::Cell, Result};
use std::collections::BTreeMap;

pub(crate) fn workbook<'a>(
    source_rows: &[(u32, Vec<Cell>)],
    headers: &[String],
    labels: &[&str],
    issues: impl IntoIterator<Item = (u32, &'a str)>,
    include_original: bool,
) -> Result<String> {
    let source: BTreeMap<_, _> = source_rows
        .iter()
        .map(|(number, cells)| (*number, cells))
        .collect();
    let mut titles = vec![
        "原表行号".to_owned(),
        "异常字段".to_owned(),
        "原因".to_owned(),
        "处理建议".to_owned(),
    ];
    titles.extend(headers.iter().enumerate().map(|(i, name)| {
        if include_original && !name.is_empty() {
            format!("第 {} 列 · {name}", i + 1)
        } else {
            format!(
                "第 {} 列 · {}",
                i + 1,
                if include_original {
                    "原值"
                } else {
                    "脱敏值"
                }
            )
        }
    }));
    let rows = issues.into_iter().map(|(row, reason)| {
        let fields: Vec<_> = labels
            .iter()
            .filter(|label| reason.contains(**label))
            .copied()
            .collect();
        let advice = if reason.contains("重复") || reason.contains("原记录编号") {
            "核对同一业务与历史档案。更正已有记录时使用导出的原编号。"
        } else if reason.contains("身份证") || reason.contains("精度") || reason.contains("文本")
        {
            "从原始证件或原表核对，设为文本后重新导入，不猜测缺失数字。"
        } else if reason.contains("家庭") || reason.contains("关联") {
            "核对源表与关联档案。家庭信息按整户修正，历史变更用已有业务流程。"
        } else {
            "按异常原因修正原表，再重新预览。"
        };
        let mut output = vec![
            row.to_string(),
            if fields.is_empty() {
                "整行（业务校验）".into()
            } else {
                fields.join("、")
            },
            reason.into(),
            advice.into(),
        ];
        let cells = source.get(&row);
        for col in 0..headers.len() {
            let item = cells
                .and_then(|cells| cells.get(col))
                .map(|cell| cell.source_text())
                .unwrap_or("");
            output.push(if item.is_empty() {
                String::new()
            } else if include_original {
                if item.chars().count() > 1000 {
                    format!(
                        "{}（已截断，查原表）",
                        item.chars().take(1000).collect::<String>()
                    )
                } else {
                    item.to_owned()
                }
            } else {
                "[已脱敏]".into()
            });
        }
        output
    });
    crate::specialty::transfer::workbook(
        "导入异常清单",
        &titles.iter().map(String::as_str).collect::<Vec<_>>(),
        &[],
        rows,
    )
}
