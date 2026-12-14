use super::*;

fn ssh_string(bytes: &[u8]) -> Vec<u8> {
    let length = u32::try_from(bytes.len()).expect("length");

    [length.to_be_bytes().as_slice(), bytes].concat()
}

/// A sign request of DATA with a test key.
fn sign_request(data: &[u8]) -> Vec<u8> {
    [
        vec![SIGN_REQUEST],
        ssh_string(b"ssh-ed25519 key"),
        ssh_string(data),
        vec![0, 0, 0, 0],
    ]
    .concat()
}

/// The data `ssh-keygen -Y sign -n NAMESPACE` signs.
fn file_signature(namespace: &str) -> Vec<u8> {
    [
        SSHSIG.to_vec(),
        ssh_string(namespace.as_bytes()),
        ssh_string(b""),
        ssh_string(b"sha512"),
        ssh_string(&[7; 64]),
    ]
    .concat()
}

#[test]
fn receipts_and_key_lists_pass() {
    let receipt = allowed(&sign_request(&file_signature("doinstruct-local-ci")));
    let keys = allowed(&[REQUEST_IDENTITIES]);

    assert_eq!(receipt, Ok(()));
    assert_eq!(keys, Ok(()));
}

/// A login (session id first), a commit signature, an added key: refused.
#[test]
fn logins_commits_and_key_changes_are_refused() {
    let login = [ssh_string(&[1; 32]), vec![50], ssh_string(b"git")].concat();
    let add_identity = [17_u8, 0, 0, 0, 1, b'x'];

    assert!(allowed(&sign_request(&login)).is_err());
    assert!(allowed(&sign_request(&file_signature("git"))).is_err());
    assert!(allowed(&sign_request(&file_signature("file"))).is_err());
    assert!(allowed(&add_identity).is_err());
    assert!(allowed(&[REQUEST_IDENTITIES, 0]).is_err());
    assert!(allowed(&sign_request(b"SSHSIG\0\0\xff\xff")).is_err());
}

#[test]
fn identity_agent_comes_from_ssh_config() {
    let home = Path::new("/home/owner");
    let onepassword = "user git\nidentityagent \"~/Library/Group Containers/op/agent.sock\"\n";

    assert_eq!(
        identity_agent(onepassword, home),
        Some(PathBuf::from("/home/owner/Library/Group Containers/op/agent.sock"))
    );
    assert_eq!(identity_agent("identityagent none\n", home), None);
    assert_eq!(identity_agent("identityagent SSH_AUTH_SOCK\n", home), None);
    assert_eq!(identity_agent("user git\n", home), None);
}

type Log = std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>;

/// A fake agent at SOCKET: each message it reads goes to the log, its reply `[6]` (success).
fn agent(socket: &Path) -> Log {
    let log = Log::default();
    let listener = UnixListener::bind(socket).expect("agent socket");
    let written = log.clone();

    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            answer_all(conn, &written);
        }
    });

    log
}

fn answer_all(mut conn: UnixStream, log: &Log) {
    while let Some(message) = read_message(&mut conn) {
        log.lock().expect("log").push(message);

        if write_message(&mut conn, &[6]).is_err() {
            return;
        }
    }
}

#[test]
fn proxy_answers_refused_messages_itself() {
    let dir = PathBuf::from(format!("/tmp/codehead-ssh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).expect("dir");

    let upstream = dir.join("agent.sock");
    let socket = dir.join("proxy.sock");
    let log = agent(&upstream);

    serve(&socket, upstream, None).expect("proxy");

    let mut conn = UnixStream::connect(&socket).expect("proxy");

    let mut call = |message: &[u8]| {
        write_message(&mut conn, message).expect("request");
        read_message(&mut conn).expect("reply")
    };

    let receipt = call(&sign_request(&file_signature("doinstruct-local-ci")));
    let commit = call(&sign_request(&file_signature("git")));
    let keys = call(&[REQUEST_IDENTITIES]);

    let log = log.lock().expect("log").clone();

    assert_eq!((receipt, commit, keys), (vec![6], vec![FAILURE], vec![6]));
    assert_eq!(
        log,
        vec![
            sign_request(&file_signature("doinstruct-local-ci")),
            vec![REQUEST_IDENTITIES]
        ]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// PROGRAM with AGENT as its agent.
fn with_agent(program: &Path, agent: &Path) -> std::process::Command {
    let mut command = std::process::Command::new(program);

    command.env("SSH_AUTH_SOCK", agent);
    command
}

/// `ssh-keygen -Y sign` through the proxy to a real agent: a receipt signed, a commit signature
/// refused. 0 `ssh-agent` on this machine: skipped.
#[test]
fn ssh_keygen_signs_receipts_through_the_proxy() {
    let tools = ["ssh-agent", "ssh-add", "ssh-keygen"].map(crate::infra::paths::which);
    let [Some(ssh_agent), Some(ssh_add), Some(keygen)] = tools else {
        return;
    };

    let dir = PathBuf::from(format!("/tmp/codehead-sshsig-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).expect("dir");

    let upstream = dir.join("agent.sock");
    let socket = dir.join("proxy.sock");
    let key = dir.join("key");
    let data = dir.join("receipt.json");

    let mut started = std::process::Command::new(&ssh_agent)
        .args(["-D", "-a"])
        .arg(&upstream)
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("ssh-agent");

    std::fs::write(&data, "{}").expect("data");

    let made = std::process::Command::new(&keygen)
        .args(["-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .output()
        .expect("ssh-keygen");

    while !upstream.exists() {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    let added = with_agent(&ssh_add, &upstream).arg(&key).output().expect("ssh-add");

    serve(&socket, upstream, None).expect("proxy");

    let sign = |namespace: &str| {
        with_agent(&keygen, &socket)
            .args(["-Y", "sign", "-q", "-n", namespace, "-f"])
            .arg(key.with_extension("pub"))
            .arg(&data)
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };

    let receipt = sign("doinstruct-local-ci");
    let commit = sign("git");

    let _ = started.kill();
    let _ = started.wait();
    let _ = std::fs::remove_dir_all(&dir);

    assert!(made.status.success(), "{made:?}");
    assert!(added.status.success(), "{added:?}");
    assert!(receipt);
    assert!(!commit);
}

/// An agent's key list of BLOBS, each with a comment.
fn identities(blobs: &[&[u8]]) -> Vec<u8> {
    let count = u32::try_from(blobs.len()).expect("count");
    let entries = blobs
        .iter()
        .flat_map(|blob| [ssh_string(blob), ssh_string(b"comment")].concat());

    [vec![IDENTITIES_ANSWER], count.to_be_bytes().to_vec(), entries.collect()].concat()
}

/// A space's proxy lists its own key only, 0 key: an empty list.
#[test]
fn a_space_lists_only_its_own_key() {
    let own = super::super::upstream::base64(b"ssh-ed25519 key");
    let reply = identities(&[b"ssh-ed25519 other", b"ssh-ed25519 key"]);

    let listed = only_keys(&reply, std::slice::from_ref(&own));
    let none = only_keys(&reply, &[]);
    let broken = only_keys(&reply[..reply.len() - 2], std::slice::from_ref(&own));

    assert_eq!(listed, identities(&[b"ssh-ed25519 key"]));
    assert_eq!(none, identities(&[]));
    assert_eq!(broken, vec![FAILURE]);
}

/// A space's proxy signs with its own key only.
#[test]
fn a_space_signs_with_its_own_key_only() {
    let request = sign_request(&file_signature("doinstruct-local-ci"));
    let own = super::super::upstream::base64(b"ssh-ed25519 key");
    let other = super::super::upstream::base64(b"ssh-ed25519 other");

    let signed = own_key(&request, std::slice::from_ref(&own));
    let refused = own_key(&request, &[other]);
    let keyless = own_key(&request, &[]);
    let listing = own_key(&[REQUEST_IDENTITIES], &[]);

    assert_eq!(signed, Ok(()));
    assert!(refused.is_err());
    assert!(keyless.is_err());
    assert_eq!(listing, Ok(()));
}
