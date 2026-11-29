use super::{Tier, valid_host};

#[test]
fn every_tier_parses_from_its_setting() {
    assert_eq!(Tier::parse("os"), Some(Tier::Os));
    assert_eq!(Tier::parse(""), Some(Tier::Os));
    assert_eq!(Tier::parse("off"), Some(Tier::Off));
    assert_eq!(Tier::parse("container"), Some(Tier::Container));
    assert_eq!(Tier::parse("ssh:me@bench-box"), Some(Tier::Ssh("me@bench-box".into())));
    assert_eq!(Tier::parse("provider:e2b"), Some(Tier::Provider("e2b".into())));
    assert_eq!(Tier::parse("docker"), None);
}

#[test]
fn an_ssh_host_never_carries_an_option_or_a_shell_character() {
    assert!(valid_host("bench-box"));
    assert!(!valid_host("-oProxyCommand=sh"));
    assert!(!valid_host("box;rm"));
    assert!(!valid_host("box name"));
    assert_eq!(Tier::parse("provider:../x"), None);
}

#[test]
fn only_ssh_and_provider_move_the_host() {
    assert!(Tier::Ssh("box".into()).moves_host());
    assert!(Tier::Provider("e2b".into()).moves_host());
    assert!(!Tier::Container.moves_host());
    assert_eq!(Tier::Ssh("box".into()).label(), "ssh:box");
}

#[test]
fn the_badge_names_the_tier() {
    use super::super::{Status, status_of};

    assert_eq!(
        status_of(&Tier::Ssh("bench-box".into()), false).map(|status| status.badge()),
        Some("⛨ ssh:bench-box".into())
    );
    assert_eq!(
        status_of(&Tier::Provider("e2b".into()), false).map(|status| status.badge()),
        Some("⛨ provider:e2b".into())
    );
    assert_eq!(status_of(&Tier::Off, false), Some(Status::Off));
    assert_eq!(status_of(&Tier::Ssh("box".into()), true), Some(Status::Off));
    assert_eq!(Status::Container.badge(), "⛨ container");
}
