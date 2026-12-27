use super::*;
#[test]
fn paths() {
    for v in [
        "..", "../world", r"D:\Maps", "x:ads", "con", "name.", "NUL.log", "a/b", "",
    ] {
        assert!(!safe(v))
    }
    assert!(safe("Новый мир 2.0"))
}
#[test]
fn props_keep_unknown() {
    let x = merge(
        "# test\nwhite-list=true\nmod_key=abc\nwhite-list=true\n",
        Props::from([("white-list".into(), "false".into())]),
    );
    assert_eq!(x.matches("white-list").count(), 1);
    assert_eq!(props(&x)["mod_key"], "abc");
    assert_eq!(props(&x)["white-list"], "false");
}
#[test]
fn invalid_command() {
    assert!(!nick("tester\nop player"));
    assert!(validate(&Props::from([("motd".into(), "test\nserver-ip=".into())])).is_err());
}
#[test]
fn log_parser() {
    let mut r = Run {
        status: "starting".into(),
        ..Default::default()
    };
    r.parse("[Server thread/INFO] [minecraft/DedicatedServer]: Done (100s)! For help, type help");
    assert_eq!(r.status, "online");
    r.parse("[Server thread/INFO]: Player joined the game");
    assert!(r.players.contains("Player"));
    r.parse("[Server thread/INFO]: <Player> Saved the game");
    assert!(!r.ack);
    r.parse("[spark-worker/INFO]: [⚡] TPS from last 5s");
    r.parse("[spark-worker/INFO]: [⚡] *20.0, 20.0, 20.0");
    assert_eq!(r.tps, Some(20.0));
}
#[test]
fn subnet() {
    assert!(net::is_ts("100.64.0.1".parse().unwrap()));
    assert!(!net::is_ts("100.128.0.1".parse().unwrap()));
    assert!(!net::is_ts("192.168.1.1".parse().unwrap()));
}
#[test]
fn simple_restore_and_combined_retention() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut p = Pack {
        id: format!("test-{}", net::token()),
        dir: tmp.path().into(),
        text: String::new(),
        cfg: Config::default(),
        p: Props::new(),
    };
    fs::create_dir_all("backups")?;
    let dir = p.dir.join("simplebackups");
    let w = p.world()?;
    for path in [&dir, &w, &p.dir.join("config")] {
        fs::create_dir(path)?;
    }
    fs::write(w.join("level.dat"), b"before")?;
    let config = p.dir.join("config/simplebackups-common.toml");
    fs::write(
        &config,
        "enabled = false\nbackupType = \"FULL_BACKUPS\"\noutputPath = \"simplebackups\"\ncreateSubDirs = false\n",
    )?;
    let make = |filename: &str, level_path: &str| -> Result<()> {
        let mut z = zip::ZipWriter::new(fs::File::create(dir.join(filename))?);
        let opts = zip::write::SimpleFileOptions::default();
        z.start_file(level_path, opts)?;
        let mut gz = flate2::write::GzEncoder::new(&mut z, flate2::Compression::fast());
        gz.write_all(&[10, 0, 0, 0])?;
        gz.finish()?;
        z.start_file("world/region/r.0.0.mca", opts)?;
        z.write_all(&[0; 8192])?;
        #[cfg(unix)]
        {
            z.start_file("world/data/mod:block.dat", opts)?;
            z.write_all(b"mod data")?;
        }
        z.finish()?;
        Ok(())
    };
    let newest = "world_2025-01-03_10-00-00.zip";
    let other = "other_2025-01-01_10-00-00.zip";
    make(other, "other/level.dat")?;
    make(newest, "world/../level.dat")?;
    assert!(backup::restore(&p, newest, |_| {}).is_err());
    assert_eq!(fs::read(w.join("level.dat"))?, b"before");
    for n in 1..=3 {
        make(
            &format!("world_2025-01-0{n}_10-00-00.zip"),
            "world/level.dat",
        )?;
    }
    assert_eq!(backup::all(&p)?.len(), 3);
    backup::restore(&p, newest, |_| {})?;
    let previous = fs::read_dir(&p.dir)?
        .flatten()
        .find(|f| {
            f.file_name()
                .to_string_lossy()
                .starts_with("campfire-before-restore-")
        })
        .unwrap();
    assert_eq!(
        fs::read(previous.path().join("world/level.dat"))?,
        b"before"
    );
    assert_eq!(fs::metadata(w.join("region/r.0.0.mca"))?.len(), 8192);
    assert_eq!(backup::list(&p.id)?.len(), 0);
    #[cfg(unix)]
    assert_eq!(fs::read(w.join("data/mod:block.dat"))?, b"mod data");
    backup::create(&p, "manual", |_| {})?;
    assert_eq!(backup::all(&p)?.len(), 4);
    p.cfg.include_simple = true;
    std::thread::sleep(Duration::from_millis(10));
    backup::create(&p, "manual", |_| {})?;
    assert_eq!(backup::all(&p)?.len(), 3);
    assert!(dir.join(newest).is_file() && dir.join(other).is_file());
    fs::write(&config, "backupType = \"MODIFIED_SINCE_FULL\"")?;
    assert!(backup::all(&p)?.iter().all(|c| !c.simple));
    fs::remove_dir_all(Path::new("backups").join(&p.id))?;
    Ok(())
}
#[test]
fn snapshots() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let w = root.join("world");
    fs::create_dir(&w).unwrap();
    let id = format!("test-{}", net::token());
    let p = Pack {
        id: id.clone(),
        dir: root.to_owned(),
        text: "".into(),
        cfg: Config::default(),
        p: Props::new(),
    };
    fs::create_dir_all("backups").unwrap();
    let dir = Path::new("backups").join(&id);
    for n in 1..=4 {
        fs::write(w.join("level.dat"), [n]).unwrap();
        backup::create(&p, "manual", |_| {}).unwrap();
        std::thread::sleep(Duration::from_millis(6))
    }
    let l = backup::list(&id).unwrap();
    assert_eq!(l.len(), 3);
    fs::write(dir.join("manual-20250101-010101-111.zip"), "bad zip").unwrap();
    assert!(backup::restore(&p, "manual-20250101-010101-111.zip", |_| {}).is_err());
    assert_eq!(fs::read(w.join("level.dat")).unwrap(), [4]);
    backup::restore(&p, &l[2].name, |_| {}).unwrap();
    assert_eq!(fs::read(w.join("level.dat")).unwrap(), [2]);
    assert_eq!(backup::list(&id).unwrap().len(), 4);
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn tls_round_trip() {
    use axum_server::tls_rustls::RustlsConfig;
    let app = Arc::new(App {
        run: Mutex::new(Run {
            status: "idle".into(),
            ..Default::default()
        }),
        client: false,
        actions: Mutex::new(()),
        quit: Default::default(),
    });
    let id = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let conf = RustlsConfig::from_pem(
        id.cert.pem().into_bytes(),
        id.key_pair.serialize_pem().into_bytes(),
    )
    .await
    .unwrap();
    let secret = net::token();
    let api = Api {
        epoch: 0,
        app,
        secret: secret.clone(),
        peer: Some("127.0.0.1".parse().unwrap()),
        local: String::new(),
    };
    let r = Router::new().route("/api", post(endpoint)).with_state(api);
    let sock = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = sock.local_addr().unwrap();
    sock.set_nonblocking(true).unwrap();
    let task = tokio::spawn(
        axum_server::from_tcp_rustls(sock, conf)
            .serve(r.into_make_service_with_connect_info::<SocketAddr>()),
    );
    let c = reqwest::Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .add_root_certificate(reqwest::Certificate::from_pem(id.cert.pem().as_bytes()).unwrap())
        .build()
        .unwrap();
    let req = |token: &str| {
        c.post(format!("https://{addr}/api"))
            .bearer_auth(token)
            .json(&json!({"op":"state"}))
    };
    assert_eq!(req("invalid").send().await.unwrap().status(), 403);
    let s = req(&secret)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(s["ok"]["remote"], true);
    let update = |target: &str, action: &str| {
        c.post(format!("https://{addr}/api"))
            .bearer_auth(&secret)
            .json(&json!({"op":"update","target":target,"action":action,"version":"999.0.0"}))
    };
    let remote = update("server", "status")
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(remote["ok"]["client"], false);
    assert_eq!(remote["ok"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(remote["ok"]["state"]["settings"]["automatic"], false);
    for (target, action) in [
        ("local", "status"),
        ("server", "install"),
        ("server", "download"),
    ] {
        let response = update(target, action)
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert!(response["error"].is_string());
    }
    let wrong = reqwest::Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .build()
        .unwrap();
    assert!(
        wrong
            .get(format!("https://{addr}/api"))
            .send()
            .await
            .is_err()
    );
    task.abort()
}

#[test]
#[ignore = "Requires explicit isolated CTE2 test fixture, Java 17 and a local-only sandbox"]
fn forge_copy() {
    let root = std::env::var("KOSTER_FORGE_TEST_ROOT").unwrap();
    let dir = Path::new(&root);
    assert!(dir.ends_with("forge-smoke/Koster") && dir.join("isolated-test").is_file());
    std::env::set_current_dir(dir).unwrap();
    let p = Pack::open("cte2").unwrap();
    assert!(!p.world().unwrap().exists());
    let mut cfg = p.cfg.clone();
    cfg.prevent_sleep = false;
    cfg.restart = false;
    cfg.interval = 0;
    cfg.on_stop = true;
    let props = Props::from([
        ("server-port".into(), "35869".into()),
        ("white-list".into(), "false".into()),
    ]);
    p.save(&cfg, props, false, false).unwrap();
    let app = Arc::new(App {
        run: Mutex::new(Run {
            id: "cte2".into(),
            status: "idle".into(),
            ..Default::default()
        }),
        client: false,
        actions: Mutex::new(()),
        quit: Default::default(),
    });
    // No HTTP listener or game relay. Only Forge itself may bind loopback.
    let begin = std::time::Instant::now();
    start(app.clone(), Pack::open("cte2").unwrap()).unwrap();
    let mut done = false;
    for i in 0..540 {
        std::thread::sleep(Duration::from_secs(1));
        let mut r = app.run.lock().unwrap();
        if i % 15 == 0 {
            println!(
                "{}s · {} · {}",
                begin.elapsed().as_secs(),
                r.status,
                r.lines
                    .back()
                    .map(|s| s.chars().take(160).collect::<String>())
                    .unwrap_or_default()
            );
        }
        if r.status == "online" && !done {
            println!("Forge ready at {}s", begin.elapsed().as_secs());
            done = true;
            r.send("list").unwrap();
            r.send("spark tps").unwrap();
            drop(r);
            std::thread::sleep(Duration::from_secs(4));
            let mut r = app.run.lock().unwrap();
            println!("TPS {:?} MSPT {:?}", r.tps, r.mspt);
            r.send("stop").unwrap();
            r.status = "stopping".into();
        } else if r.pid == 0 {
            if !done {
                for l in r.lines.iter().rev().take(12) {
                    println!("{l}")
                }
            }
            drop(r);
            let _lock = app.actions.lock().unwrap();
            assert!(done);
            assert!(app.run.lock().unwrap().error.is_empty());
            assert!(p.world().unwrap().join("level.dat").is_file());
            assert_eq!(backup::list(&p.id).unwrap().len(), 1);
            return;
        } else if i == 480 {
            let _ = r.send("stop");
        }
    }
    panic!("Forge timeout")
}

#[test]
fn spark_from_cte_console() {
    let mut r = Run::default();
    let prefix =
        "[spark-worker-pool-1-thread-1/INFO] [net.minecraft.server.MinecraftServer/]: [⚡] ";
    for line in [
        "TPS from last 5s, 10s, 1m, 5m, 15m:",
        " 20.0, 20.0, 20.0, 20.0, 20.0",
        "",
        "CPU usage from last 10s, 1m, 15m:",
        " 47%, 43%, 47%  (system)",
    ] {
        r.parse(&format!("{prefix}{line}"));
    }
    assert_eq!(r.tps, Some(20.0));
    assert_eq!(r.mspt, None);
    r.parse(&format!(
        "{prefix}Tick durations (min/med/95%ile/max ms) from last 10s, 1m:"
    ));
    r.parse(&format!(
        "{prefix} 4.2/11.4/50.7/209.3; 4.2/12.1/25.8/209.3"
    ));
    assert_eq!(r.mspt, Some(11.4));
    r.parse("> Memory usage:");
    r.parse("    7.6 GB / 9.0 GB   (84%)");
    assert!(r.heap.contains("7.6 GB"));
}
