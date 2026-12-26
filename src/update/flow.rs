// Exercises the actual process handoff, not a mock of the replacement API.
// CAMPFIRE_OLD must be a trusted lower-version build with the same public key.
use super::*;
use std::process::{Command, Stdio};
use tokio::time::sleep;

async fn call(link: &str, body: Value) -> Result<Value> {
    let (base, token) = link.split_once("/#").context("No launch URL")?;
    ensure!(base.starts_with("http://127.0.0.1:"), "Expected loopback");
    let r = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()?
        .post(format!("{base}/api"))
        .header("origin", base)
        .bearer_auth(token)
        .json(&body)
        .send()
        .await?
        .json::<Value>()
        .await?;
    ensure!(r["error"].is_null(), "{}", r["error"]);
    Ok(r["ok"].clone())
}
async fn wait_link(path: &Path, old: &str) -> Result<String> {
    for _ in 0..250 {
        if let Ok(link) = fs::read_to_string(path)
            && link != old
            && call(
                &link,
                json!({"op":"update","target":"local","action":"status"}),
            )
            .await
            .is_ok()
        {
            return Ok(link);
        }
        sleep(Duration::from_millis(200)).await;
    }
    bail!("Panel did not come up")
}
async fn exercise(client: bool, rollback: bool, online: bool) -> Result<()> {
    let files = PathBuf::from(std::env::var("CAMPFIRE_RELEASE")?);
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let role = if client { "pc" } else { "server" };
    let data = root.join("data/v2");
    let folder = data.join(format!("updates-{role}"));
    fs::create_dir_all(&folder)?;
    let (name, exe) = asset(client, cfg!(windows));
    let target = root.join(exe);
    fs::copy(std::env::var("CAMPFIRE_OLD")?, &target)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
    }
    let old = sha(&fs::read(&target)?);
    let release: Manifest = read(&files.join("update.json"))?;
    let new = &release.assets[name].binary;
    assert_ne!(&old, new);
    atomic(&data.join("sentinel"), b"preserve")?;
    atomic(
        &data.join("network.json"),
        br#"{"manage":false,"game":false,"tail":false}"#,
    )?;
    store(
        &folder.join("settings.json"),
        &Settings {
            check: online,
            ..Default::default()
        },
    )?;
    if !online {
        for f in ["update.json", "update.json.sig"] {
            fs::copy(files.join(f), folder.join(f))?;
        }
        fs::copy(files.join(name), folder.join("package"))?;
    }
    if rollback {
        // A directory cannot be replaced by the file used for the readiness handshake.
        fs::create_dir(folder.join("ready"))?;
    }
    let mut c = Command::new(&target);
    c.current_dir(root).arg("--headless").stdin(Stdio::null());
    if cfg!(unix) && !rollback {
        c.env("INVOCATION_ID", "test-managed");
    }
    let mut initial = hidden(&mut c).spawn()?;
    let path = data.join(if client { "pc.url.txt" } else { "host.url.txt" });
    let result = async {
        let first = wait_link(&path, "").await?;
        let status = json!({"op":"update","target":"local","action":"status"});
        let mut u = call(&first, status.clone()).await?;
        if online {
            for _ in 0..200 {
                if u["state"]["ready"] == true {
                    break;
                }
                ensure!(
                    txt(&u["state"], "error").is_empty(),
                    "{}",
                    u["state"]["error"]
                );
                sleep(Duration::from_millis(300)).await;
                u = call(&first, status.clone()).await?;
            }
        }
        ensure!(
            u["state"]["ready"] == true && u["state"]["latest"] == VERSION,
            "No verified candidate: {u}"
        );
        call(
            &first,
            json!({"op":"update","action":"install","target":"local","version":VERSION}),
        )
        .await?;
        let mut link = wait_link(&path, &first).await?;
        for _ in 0..100 {
            if let Ok(v) = fs::read_to_string(&path) {
                link = v;
            }
            if let Ok(state) = call(&link, status.clone()).await {
                let got = txt(&state["state"]["result"], "message");
                if !got.is_empty() {
                    let digest = sha(&fs::read(&target)?);
                    ensure!(
                        &digest == if rollback { &old } else { new },
                        "Wrong binary after handoff: {got}"
                    );
                    ensure!(
                        rollback == (state["state"]["result"]["blocked"] == VERSION),
                        "Unexpected rollback flag"
                    );
                    ensure!(
                        sha(&fs::read(folder.join("previous.bin"))?) == old,
                        "Previous binary lost"
                    );
                    ensure!(
                        fs::read(data.join("sentinel"))? == b"preserve",
                        "Data changed"
                    );
                    println!("{role} {got}");
                    sleep(Duration::from_millis(2300)).await;
                    return Ok(());
                }
            }
            sleep(Duration::from_millis(250)).await;
        }
        bail!("Result timeout")
    }
    .await;
    if let Ok(link) = fs::read_to_string(path) {
        let _ = call(&link, json!({"op":"quit"})).await;
    }
    sleep(Duration::from_millis(750)).await;
    if initial.try_wait()?.is_none() {
        let _ = initial.kill();
        let _ = initial.wait();
    }
    result
}
#[tokio::test]
#[ignore = "Requires disposable older build and signed local release"]
async fn process_handoff() -> Result<()> {
    exercise(false, false, false).await?;
    exercise(false, true, false).await?;
    if cfg!(windows) {
        exercise(true, false, false).await?;
        exercise(true, true, false).await?;
    }
    Ok(())
}
#[tokio::test]
#[ignore = "Run against public GitHub only after publishing"]
async fn public_upgrade() -> Result<()> {
    exercise(cfg!(windows), false, true).await
}
