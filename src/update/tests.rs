use super::*;
use ring::signature::KeyPair;

#[test]
fn ordering_and_channels() {
    let versions = || {
        vec![
            ("v2.0.0-beta.9", false, true),
            ("v2.0.0-beta.10", false, true),
            ("v1.9.9", false, false),
            ("v2.1.0", true, false),
            ("v88.0.0-rc.2", true, true),
            ("nightly", false, false),
            ("v2.0.0+build", false, false),
        ]
        .into_iter()
        .map(|(tag_name, draft, prerelease)| Release {
            tag_name: tag_name.into(),
            draft,
            prerelease,
        })
        .collect()
    };
    let current = Version::parse("2.0.0-beta.5").unwrap();
    assert_eq!(
        choose(versions(), Channel::Beta, &current)
            .unwrap()
            .to_string(),
        "2.0.0-beta.10"
    );
    assert!(choose(versions(), Channel::Stable, &current).is_none());
    assert!(newer("2.0.0", Channel::Stable, &current).is_some());
    assert!(newer("2.0.0-beta.5", Channel::Beta, &current).is_none());
    assert!(newer("2.0.0-beta.10", Channel::Stable, &current).is_none());
}
#[test]
fn verified_metadata() {
    let pair = signature::Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
    let key = pair.public_key().as_ref();
    let mut data = serde_json::to_vec(
        &json!({"schema":1,"repo":REPO,"version":"999.0.0","assets":{},"notes":"Интерфейс"}),
    )
    .unwrap();
    let sig = pair.sign(&data);
    assert!(authenticate(&data, sig.as_ref(), "999.0.0", Channel::Beta, key).is_ok());
    assert!(authenticate(&data, sig.as_ref(), "999.0.0", Channel::Beta, TRUST).is_err());
    assert!(authenticate(&data, sig.as_ref(), "999.0.1", Channel::Beta, key).is_err());
    data.push(b' ');
    assert!(authenticate(&data, sig.as_ref(), "999.0.0", Channel::Beta, key).is_err());
}
#[test]
fn windows_archives() {
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    zip.start_file("Campfire-PC.exe", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"app").unwrap();
    let mut buf = zip.finish().unwrap().into_inner();
    let mut a = Artifact {
        size: buf.len(),
        sha256: sha(&buf),
        binary: sha(b"app"),
    };
    assert_eq!(checked_binary(&buf, &a, true, true).unwrap(), b"app");
    assert!(checked_binary(&buf, &a, false, true).is_err());
    a.binary = sha(b"bad");
    assert!(checked_binary(&buf, &a, true, true).is_err());
    a.binary = sha(b"app");
    buf[0] ^= 1;
    assert!(checked_binary(&buf, &a, true, true).is_err());
}
#[test]
fn linux_archive() {
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
        vec![],
        flate2::Compression::fast(),
    ));
    let mut h = tar::Header::new_gnu();
    h.set_size(3);
    h.set_mode(0o755);
    tar.append_data(&mut h, "campfire", &b"elf"[..]).unwrap();
    let bytes = tar.into_inner().unwrap().finish().unwrap();
    let a = Artifact {
        size: bytes.len(),
        sha256: sha(&bytes),
        binary: sha(b"elf"),
    };
    assert_eq!(checked_binary(&bytes, &a, false, false).unwrap(), b"elf");
}
#[test]
fn never_replace_while_busy() {
    let app = Arc::new(App {
        client: false,
        actions: Mutex::new(()),
        run: Mutex::new(Run::default()),
        quit: Default::default(),
    });
    {
        let mut r = app.run.lock().unwrap();
        r.updates.queued = true;
        r.pid = 42;
    }
    activate(&app).unwrap();
    {
        let mut r = app.run.lock().unwrap();
        assert!(r.updates.queued);
        r.pid = 0;
        r.busy = "backup".into();
    }
    activate(&app).unwrap();
    {
        let mut r = app.run.lock().unwrap();
        assert!(r.updates.queued);
        r.busy.clear();
        r.updates.failed_stop = true;
    }
    assert!(activate(&app).is_err());
    assert!(!app.run.lock().unwrap().updates.applying);
}
#[test]
#[ignore = "Requires a locally staged signed release"]
fn signed_assets() {
    let folder = PathBuf::from(std::env::var("CAMPFIRE_RELEASE").unwrap());
    let raw = fs::read(folder.join("update.json")).unwrap();
    let sig = fs::read(folder.join("update.json.sig")).unwrap();
    signature::UnparsedPublicKey::new(&signature::ED25519, TRUST)
        .verify(&raw, &sig)
        .unwrap();
    let m: Manifest = serde_json::from_slice(&raw).unwrap();
    assert_eq!(m.version, VERSION);
    assert_eq!(m.repo, REPO);
    for (name, client, win) in [
        ("Campfire-PC-Windows-x64.zip", true, true),
        ("Campfire-Server-Windows-x64.zip", false, true),
        ("Campfire-Server-Linux-x64.tar.gz", false, false),
        ("Campfire-Server-macOS-arm64.tar.gz", false, false),
    ] {
        let bytes = fs::read(folder.join(name)).unwrap();
        assert!(checked_binary(&bytes, &m.assets[name], client, win).is_ok());
    }
}
