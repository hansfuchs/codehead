use super::*;

#[test]
fn stat_gives_cpu_ticks_and_rss_past_a_name_with_spaces() {
    let text = "4242 (node (dev) x) S 1 4242 4242 0 -1 4194304 100 0 0 0 250 50 0 0 20 0 11 0 \
                9000 123456789 3072 18446744073709551615";

    let parsed = parse_stat(text);

    assert_eq!(parsed, Some((300, 3072)));
}

#[test]
fn only_listening_rows_give_a_port() {
    let listen = "   1: 00000000:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 55123 1";
    let open = "   2: 0100007F:9C40 0100007F:A1B2 01 00000000:00000000 00:00000000 00000000  1000        0 55124 1";
    let header = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode";

    let rows: Vec<Option<(u64, u16)>> = [listen, open, header].map(parse_listener).into();

    assert_eq!(rows, [Some((55123, 8080)), None, None]);
}

#[test]
fn cpu_is_the_tick_difference_per_second() {
    let busy = cpu_percent(1000, 1200, 2.0, 100);
    let ended = cpu_percent(1000, 400, 2.0, 100);

    assert_eq!(busy, 100);
    assert_eq!(ended, 0);
}

#[cfg(target_os = "linux")]
#[test]
fn this_process_has_rss() {
    let usage = of(&[(std::process::id(), "t".into())]);

    let own = &usage["t"];

    assert_eq!(own.processes, 1);
    assert!(own.rss_kib > 0);
}
