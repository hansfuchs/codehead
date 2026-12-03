use super::*;
use crate::infra::config::Sandbox;

#[test]
fn seatbelt_shares_the_owners_network_unless_strict() {
    let backend = Backend::Seatbelt("/usr/bin/sandbox-exec".into());
    let strict = Sandbox {
        strict: true,
        ..Sandbox::default()
    };

    let open = network(&backend, "thread", &Sandbox::default());
    let closed = network(&backend, "thread", &strict);

    assert_eq!(open, Network::On);
    assert!(matches!(closed, Network::Proxy(Endpoint::Tcp(_))));
}
