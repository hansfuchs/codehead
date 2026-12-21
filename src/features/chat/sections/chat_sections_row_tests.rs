use super::*;

#[test]
fn times_stay_short() {
    let texts = [900, 4_000, 95_000, 3_900_000, 14 * 3_600_000, 130 * 3_600_000].map(clock_text);

    assert_eq!(texts, ["0s", "4s", "1m 35s", "1h 5m", "14h", "5d"]);
}

#[test]
fn counts_read_as_words() {
    assert_eq!(counted(1, "line"), "1 line");
    assert_eq!(counted(2_058, "line"), "2,058 lines");
    assert_eq!(plus_minus(1_200, 0), "+1,200");
    assert_eq!(plus_minus(3, 4), "+3 −4");
}
