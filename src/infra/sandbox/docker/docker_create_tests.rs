use super::*;

use crate::infra::fixture::temp_dir;
use crate::infra::sandbox::Policy;
use std::path::PathBuf;

/// A guard over a home with a written repo and hidden keys.
fn guard(tag: &str) -> (PathBuf, Guard) {
    let home = temp_dir(tag).canonicalize().expect("temp dir");

    std::fs::create_dir_all(home.join("repo")).expect("repo");
    std::fs::create_dir_all(home.join(".ssh")).expect("keys");

    let policy = Policy {
        write: vec![home.join("repo")],
        hide: vec![home.join(".ssh")],
        ..Policy::default()
    };
    let guard = Guard {
        rules: policy.rules(),
        roots: vec![home.clone()],
        empty: home.join("empty"),
        own: None,
    };

    (home, guard)
}

fn host(config: &Value) -> Value {
    json!({ "Image": "postgres:16", "HostConfig": config })
}

#[test]
fn privileges_beyond_the_sandbox_are_refused() {
    let (_, guard) = guard("docker-privileges");

    for config in [
        json!({ "Privileged": true }),
        json!({ "CapAdd": ["cap_sys_admin"] }),
        json!({ "CapAdd": ["ALL"] }),
        json!({ "Devices": [{ "PathOnHost": "/dev/sda" }] }),
        json!({ "PidMode": "host" }),
        json!({ "NetworkMode": "host" }),
        json!({ "UsernsMode": "host" }),
        json!({ "SecurityOpt": ["seccomp=unconfined"] }),
        json!({ "SecurityOpt": ["label=disable"] }),
        json!({ "Runtime": "nvidia" }),
        json!({ "MaskedPaths": [] }),
        json!({ "VolumesFrom": ["owner-db"] }),
        json!({ "privileged": true }),
        json!({ "binds": ["/:/host"] }),
        json!({ "Bind\u{17f}": ["/:/host"] }),
        json!({ "CapAdd": "ALL" }),
        json!({ "Mounts": [{ "type": "bind", "Type": "volume", "source": "/", "Target": "/h" }] }),
    ] {
        assert!(container(&mut host(&config), &guard).is_err(), "{config}");
    }
}

#[test]
fn usual_dev_containers_pass() {
    let (_, guard) = guard("docker-usual");

    for config in [
        json!({ "PortBindings": { "5432/tcp": [{ "HostPort": "5432" }] } }),
        json!({ "CapAdd": ["NET_ADMIN", "CAP_SYS_PTRACE"] }),
        json!({ "SecurityOpt": ["no-new-privileges:true"] }),
        json!({ "NetworkMode": "bridge", "PidMode": "container:db" }),
        json!({ "Binds": ["pgdata:/var/lib/postgresql/data"] }),
        json!({ "Mounts": [{ "Type": "tmpfs", "Target": "/tmp" }] }),
    ] {
        assert_eq!(container(&mut host(&config), &guard), Ok(()), "{config}");
    }

    assert_eq!(container(&mut json!({ "Image": "x" }), &guard), Ok(()));
}

/// A short bind: its real source, read only outside the write paths, the hidden keys under a tmpfs on top.
#[test]
fn binds_are_rewritten_to_the_sandboxs_rules() {
    let (home, guard) = guard("docker-binds");
    let repo = home.join("repo");
    let mut body = host(&json!({ "Binds": [
        format!("{}/./repo:/app", home.display()),
        format!("{}:/h:z", home.display()),
    ] }));

    let checked = container(&mut body, &guard);

    assert_eq!(checked, Ok(()));
    assert_eq!(
        body["HostConfig"]["Binds"],
        json!([
            format!("{}:/app", repo.display()),
            format!("{}:/h:z,ro", home.display())
        ])
    );
    assert_eq!(
        body["HostConfig"]["Mounts"],
        json!([
            { "Type": "tmpfs", "Target": "/h/.ssh" },
            { "Type": "bind", "Source": repo, "Target": "/h/repo", "ReadOnly": false },
        ])
    );
}

#[test]
fn long_mounts_are_checked_too() {
    let (home, guard) = guard("docker-mounts");
    let mut body = host(&json!({ "Mounts": [
        { "Type": "bind", "Source": home, "Target": "/h", "ReadOnly": false },
    ] }));

    let checked = container(&mut body, &guard);
    let keys = container(
        &mut host(&json!({ "Mounts": [{ "Type": "bind", "Source": home.join(".ssh"), "Target": "/k" }] })),
        &guard,
    );
    let driver = container(
        &mut host(&json!({ "Mounts": [{ "Type": "volume", "Target": "/v",
            "VolumeOptions": { "DriverConfig": { "Name": "local", "Options": { "o": "bind" } } } }] })),
        &guard,
    );
    let pipe = container(
        &mut host(&json!({ "Mounts": [{ "Type": "npipe", "Target": "/p" }] })),
        &guard,
    );

    assert_eq!(checked, Ok(()));
    assert_eq!(body["HostConfig"]["Mounts"][0]["ReadOnly"], json!(true));
    assert_eq!(body["HostConfig"]["Mounts"][1]["Type"], json!("tmpfs"));
    assert!(keys.is_err());
    assert!(driver.is_err());
    assert!(pipe.is_err());
}

#[test]
fn execs_and_volumes_stay_unprivileged() {
    assert!(exec(&json!({ "Privileged": true, "Cmd": ["sh"] })).is_err());
    assert_eq!(exec(&json!({ "Cmd": ["sh"], "User": "root" })), Ok(()));
    assert_eq!(volume(&json!({ "Name": "data" })), Ok(()));
    assert_eq!(
        volume(&json!({ "Name": "data", "Driver": "local", "DriverOpts": {} })),
        Ok(())
    );
    assert!(volume(&json!({ "Name": "x", "DriverOpts": { "type": "none", "o": "bind", "device": "/" } })).is_err());
    assert!(volume(&json!({ "Name": "x", "Driver": "sshfs" })).is_err());
}

/// The daemon matches keys in any case: another spelling of a checked key is refused, free-form keys pass.
#[test]
fn other_spellings_of_checked_keys_are_refused() {
    let (_, guard) = guard("docker-spelling");

    let lower = json!({ "Image": "x", "hostconfig": { "Privileged": true } });
    let labels =
        json!({ "Image": "x", "Labels": { "binds": "ü" }, "HostConfig": { "Sysctls": { "a.privileged": "1" } } });

    assert!(container(&mut lower.clone(), &guard).is_err());
    assert_eq!(container(&mut labels.clone(), &guard), Ok(()));
    assert!(exec(&json!({ "privileged": true })).is_err());
    assert!(volume(&json!({ "driveropts": { "o": "bind" } })).is_err());
}

/// The daemon restarts a container by itself, its bind sources unchecked: only one without a bind may.
#[test]
fn a_container_with_a_bind_never_restarts_by_itself() {
    let (home, guard) = guard("docker-restart");
    let always = json!({ "Name": "always" });
    let mut bound = host(&json!({ "RestartPolicy": always, "Binds": [format!("{}/repo:/app", home.display())] }));
    let mut named = host(&json!({ "RestartPolicy": always, "Binds": ["data:/d"] }));

    let checked = (container(&mut bound, &guard), container(&mut named, &guard));

    assert_eq!(checked, (Ok(()), Ok(())));
    assert_eq!(bound["HostConfig"]["RestartPolicy"]["Name"], json!("no"));
    assert_eq!(named["HostConfig"]["RestartPolicy"]["Name"], json!("always"));
    assert!(update(&json!({ "RestartPolicy": always })).is_err());
    assert!(update(&json!({ "RestartPolicy": { "name": "always" } })).is_err());
    assert_eq!(
        update(&json!({ "Memory": 1024, "RestartPolicy": { "Name": "no" } })),
        Ok(())
    );
}

#[test]
fn builds_stay_off_the_hosts_network() {
    let head = |request: &str| Head::parse(format!("{request}\r\n\r\n").as_bytes()).expect("head");

    for refused in [
        "POST /build?t=x&networkmode=host HTTP/1.1",
        "POST /build?network%6Dode=h%6Fst HTTP/1.1",
        "POST /build?networkmode=bridge&networkmode=host HTTP/1.1",
        "POST /build?cgroupparent=/x HTTP/1.1",
        "POST /build HTTP/1.1\r\nContent-Type: application/x-www-form-urlencoded",
    ] {
        assert!(build(&head(refused)).is_err(), "{refused}");
    }

    assert_eq!(
        build(&head("POST /build?t=x&networkmode=default&cgroupparent= HTTP/1.1")),
        Ok(())
    );
}
