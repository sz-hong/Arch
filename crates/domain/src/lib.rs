//! Service state is independent of IPC and persistence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceState {
    Paused,
    Accepting,
}

pub const MAX_MONEY: i64 = 9_007_199_254_740_991;

/// Synthetic tariff v1, in micro-USD per million input/output tokens.
pub fn quote(input: i64, output: i64, input_rate: i64, output_rate: i64) -> Option<i64> {
    if [input, output, input_rate, output_rate]
        .iter()
        .any(|&n| n < 0)
    {
        return None;
    }
    let cost =
        i128::from(input) * i128::from(input_rate) + i128::from(output) * i128::from(output_rate);
    let rounded = (cost + 999_999) / 1_000_000;
    (rounded <= i128::from(MAX_MONEY)).then_some(rounded as i64)
}

#[test]
fn rounds_up_once_and_never_wraps() {
    assert_eq!(quote(1, 1, 1, 1), Some(1));
    assert_eq!(quote(80, 50, 250000, 1000000), Some(70));
    assert_eq!(quote(-1, 0, 1, 1), None);
    assert_eq!(quote(i64::MAX, i64::MAX, i64::MAX, i64::MAX), None);
}
