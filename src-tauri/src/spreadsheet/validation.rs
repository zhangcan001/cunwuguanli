pub(crate) use crate::population::identity::{date, id_info};

pub(crate) fn scientific(value: &str) -> bool {
    let Some((number, exponent)) = value.split_once(['e', 'E']) else {
        return false;
    };
    let exponent = exponent.trim_start_matches(['+', '-']);
    !exponent.is_empty()
        && exponent.bytes().all(|b| b.is_ascii_digit())
        && number.parse::<f64>().is_ok()
}
