use super::*;

#[test]
fn devices_list_each_tier_once_and_mark_the_settings_one() {
    let devices = list(&Tier::Ssh("box".into()), &["fly".into()]);

    let tiers: Vec<String> = devices.iter().map(|device| device.tier.label()).collect();

    assert_eq!(tiers, ["os", "container", "ssh:box", "provider:fly"]);
    assert!(devices[2].default && !devices[0].default);

    let devices = list(&Tier::Os, &[]);

    assert_eq!(devices.len(), 2);
    assert!(devices[0].default);
}

#[test]
fn a_device_matches_by_name_detail_and_tier() {
    let devices = list(&Tier::Ssh("build-box".into()), &[]);

    let hits: Vec<&str> = devices
        .iter()
        .filter(|device| device.matches("bbox"))
        .map(|device| device.name.as_str())
        .collect();

    assert_eq!(hits, ["build-box"]);
    assert!(devices.iter().all(|device| device.matches("")));
    assert!(devices[1].matches("dock"));
}
