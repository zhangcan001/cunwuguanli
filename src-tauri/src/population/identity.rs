use super::Result;

fn iso_date(y: u32, m: u32, d: u32) -> Option<String> {
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    (y > 0 && y <= 9999 && d > 0 && d <= days).then(|| format!("{y:04}-{m:02}-{d:02}"))
}

pub(crate) fn date(value: &str) -> Result<String> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(String::new());
    }
    let separated = value.replace(['/', '.', '年', '月'], "-");
    let clean = separated.trim_end_matches('日');
    let parsed = if clean.len() == 8 && clean.bytes().all(|b| b.is_ascii_digit()) {
        iso_date(
            clean[..4].parse().unwrap(),
            clean[4..6].parse().unwrap(),
            clean[6..8].parse().unwrap(),
        )
    } else {
        let parts: Vec<_> = clean.split('-').collect();
        match parts.as_slice() {
            [y, m, d]
                if y.len() == 4 && (1..=2).contains(&m.len()) && (1..=2).contains(&d.len()) =>
            {
                let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
                if digits(y) && digits(m) && digits(d) {
                    iso_date(y.parse().unwrap(), m.parse().unwrap(), d.parse().unwrap())
                } else {
                    None
                }
            }
            _ => None,
        }
    };
    parsed.ok_or_else(|| "日期无效。请使用年-月-日，Excel 序列值请将单元格设为日期格式。".into())
}

pub(crate) fn id_info(value: &str) -> Result<(zeroize::Zeroizing<String>, String, &'static str)> {
    let id = zeroize::Zeroizing::new(
        crate::population::residents::normalized_id(value)
            .ok_or("身份证须为 18 位文本号码，末位可为 X；请检查科学计数法或精度丢失。")?,
    );
    let b = id.as_bytes();
    let weights = [7u32, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
    let sum: u32 = b[..17]
        .iter()
        .zip(weights)
        .map(|(digit, weight)| u32::from(digit - b'0') * weight)
        .sum();
    if b"10X98765432"[(sum % 11) as usize] != b[17] {
        return Err("身份证校验码不正确，请核对原始证件。".into());
    }
    let birth = date(&id[6..14]).map_err(|_| "身份证内的出生日期不合法。")?;
    let gender = if (b[16] - b'0') % 2 == 0 {
        "female"
    } else {
        "male"
    };
    Ok((id, birth, gender))
}

pub(crate) fn check_profile(raw: &str, birth: &str, gender: &str, today: &str) -> Result<()> {
    let (_, expected_birth, expected_gender) = id_info(raw)?;
    if expected_birth.as_str() > today || (!birth.is_empty() && birth != expected_birth) {
        return Err("待复核：身份证出生日期晚于今天或与档案出生日期不一致。".into());
    }
    if matches!(gender, "male" | "female") && gender != expected_gender {
        return Err("待复核：身份证标示的性别与档案性别不一致。".into());
    }
    Ok(())
}
