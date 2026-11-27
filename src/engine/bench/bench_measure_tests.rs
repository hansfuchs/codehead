use super::*;

#[test]
fn rounds_split_the_runs() {
    assert_eq!(rounds(15), (5, 3));
    assert_eq!(rounds(3), (3, 1));
    assert_eq!(rounds(7), (5, 2));
    assert_eq!(rounds(0), (1, 0));
}

#[test]
fn the_export_gives_each_side_by_name_in_any_order() {
    let json = r#"{"results": [
        {"command": "branch", "times": [0.2, 0.3], "memory_usage_byte": [200, 300]},
        {"command": "base", "times": [0.1, 0.15], "memory_usage_byte": [100, 150]}
    ]}"#;

    let (base, branch) = parse_export(json, Metric::Time).unwrap();
    let (memory, _) = parse_export(json, Metric::Memory).unwrap();

    assert_eq!(base, [0.1, 0.15]);
    assert_eq!(branch, [0.2, 0.3]);
    assert_eq!(memory, [100.0, 150.0]);
}

#[test]
fn hyperfine_2_measurements_by_name() {
    let json = r#"{"schema_version": 2, "results": [
        {"command": "cd b && x", "name": "base", "measurements": [
            {"time_wall_clock": {"value": 0.5, "unit": "second"}, "memory_peak_resident": {"value": 10.0, "unit": "byte"}}
        ]},
        {"command": "cd n && x", "name": "branch", "measurements": [
            {"time_wall_clock": {"value": 0.7, "unit": "second"}, "memory_peak_resident": {"value": 12.0, "unit": "byte"}}
        ]}
    ]}"#;

    let (base, branch) = parse_export(json, Metric::Time).unwrap();
    let (_, memory) = parse_export(json, Metric::Memory).unwrap();

    assert_eq!(base, [0.5]);
    assert_eq!(branch, [0.7]);
    assert_eq!(memory, [12.0]);
}

#[test]
fn an_old_hyperfine_without_memory_says_so() {
    let json = r#"{"results": [{"command": "base", "times": [1.0]}, {"command": "branch", "times": [1.0]}]}"#;

    let error = parse_export(json, Metric::Memory).unwrap_err();

    assert!(error.contains("1.19"), "{error}");
}

#[test]
fn size_reads_the_last_number() {
    assert_eq!(last_number("target/release/app: 4812 bytes\n"), Some(4812.0));
    assert_eq!(last_number("v1.2 size 10.5\n"), Some(10.5));
    assert_eq!(last_number("none"), None);
}
