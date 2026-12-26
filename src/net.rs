use super::*;
use axum_server::tls_rustls::RustlsConfig;
use std::net::{IpAddr, Ipv4Addr};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;

pub const POLICY: &str = "data/v2/network.json";
pub const KEY: &str = "data/v2/Koster2.key";
pub const CLIENT: &str = "data/v2/pc.key";
const IDENT: &str = "data/v2/identity.json";
pub const ADMIN: u16 = 38443;
#[cfg(windows)]
fn protect(mut b: Vec<u8>, encode: bool) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let input = CRYPT_INTEGER_BLOB {
        pbData: b.as_mut_ptr(),
        cbData: b.len().try_into()?,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // DPAPI owns the output allocation until LocalFree. Never display system prompts.
    unsafe {
        let ok = if encode {
            CryptProtectData(&input, null(), null(), null(), null(), 1, &mut output)
        } else {
            CryptUnprotectData(&input, null_mut(), null(), null(), null(), 1, &mut output)
        };
        ensure!(
            ok != 0,
            "Windows не смогла прочитать ключ. Повтори привязку."
        );
        let out = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(out)
    }
}
#[cfg(not(windows))]
fn protect(b: Vec<u8>, _: bool) -> Result<Vec<u8>> {
    Ok(b)
}
pub fn remember(t: &Ticket) -> Result<()> {
    atomic(Path::new(CLIENT), protect(serde_json::to_vec(t)?, true)?)
}
pub fn recall() -> Result<Ticket> {
    Ok(serde_json::from_slice(&protect(fs::read(CLIENT)?, false)?)?)
}
pub fn token() -> String {
    rand::random::<[u8; 32]>()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Network {
    pub host: String,
    pub pc: String,
    pub game: bool,
    pub manage: bool,
    pub tail: bool,
}
impl Default for Network {
    fn default() -> Self {
        Self {
            host: String::new(),
            pc: String::new(),
            game: false,
            manage: false,
            tail: true,
        }
    }
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Ticket {
    pub host: String,
    pub cert: String,
    pub key: String,
}
#[derive(Serialize, Deserialize, Clone)]
struct Identity {
    ticket: Ticket,
    private: String,
}
pub fn is_ts(ip: Ipv4Addr) -> bool {
    ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1])
}
fn detect(verified: Option<Ipv4Addr>) -> Value {
    let mut lan = vec![];
    let mut tail = vec![];
    for i in if_addrs::get_if_addrs().unwrap_or_default() {
        let IpAddr::V4(ip) = i.ip() else { continue };
        let n = i.name.to_lowercase();
        let item = json!({"name":i.name,"ip":ip});
        if is_ts(ip) && (n.contains("tailscale") || (n.starts_with("utun") && verified == Some(ip)))
        {
            tail.push(item)
        } else if ip.is_private()
            && ![
                "tun",
                "tailscale",
                "hyper-v",
                "vpn",
                "virtualbox",
                "vmware",
                "vethernet",
                "docker",
                "wsl",
            ]
            .iter()
            .any(|s| n.contains(s))
        {
            lan.push(item)
        }
    }
    json!({"lan":lan,"tail":tail})
}
fn valid_lan(n: &Network, dev: &Value) -> Result<()> {
    let h = n.host.parse::<Ipv4Addr>().context("Выбери LAN-адрес")?;
    let p =
        n.pc.parse::<Ipv4Addr>()
            .context("Нужен IPv4 основного ПК")?;
    ensure!(
        h.is_private()
            && p.is_private()
            && h != p
            && dev["lan"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x["ip"] == n.host),
        "Проверь адреса LAN"
    );
    Ok(())
}
pub fn load() -> Result<Network> {
    if Path::new(POLICY).exists() {
        return read(Path::new(POLICY));
    }
    let mut n = Network::default();
    if let Ok(v) = read::<Value>(Path::new("data/network.json")) {
        n.host = txt(&v, "host").into();
        n.pc = txt(&v, "pc").into();
        n.game = v["game"] == true
    }
    Ok(n)
}
pub fn configure(n: &Network, rotate: bool) -> Result<()> {
    if n.manage || n.game {
        valid_lan(n, &detect(None))?
    }
    if n.manage {
        let old: Option<Identity> = read(Path::new(IDENT)).ok();
        let id = if let Some(i) = old.filter(|x| !rotate && x.ticket.host == n.host) {
            i
        } else {
            let k = rcgen::generate_simple_self_signed(vec![n.host.clone()])?;
            Identity {
                ticket: Ticket {
                    host: n.host.clone(),
                    cert: k.cert.pem(),
                    key: token(),
                },
                private: k.key_pair.serialize_pem(),
            }
        };
        store(Path::new(IDENT), &id)?;
        store(Path::new(KEY), &id.ticket)?
    }
    store(Path::new(POLICY), n)
}
pub async fn remote(t: &Ticket, v: &Value) -> Result<Value> {
    let host = t.host.parse::<Ipv4Addr>()?;
    ensure!(
        host.is_private() && t.key.len() == 64 && t.cert.len() < 6000,
        "Некорректный ключ Костра 2.0"
    );
    let c = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .tls_built_in_root_certs(false)
        .add_root_certificate(reqwest::Certificate::from_pem(t.cert.as_bytes())?)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(20))
        .build()?;
    let res = c
        .post(format!("https://{host}:{ADMIN}/api"))
        .bearer_auth(&t.key)
        .json(v)
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                anyhow::anyhow!(
                    "Тайм-аут {host}:{ADMIN}. Проверь питание, LAN и запуск Костра на сервере."
                )
            } else {
                anyhow::anyhow!(
                    "Соединение с {host} не установлено. Проверь адрес, TLS и ключ 2.0. {e:#}"
                )
            }
        })?;
    ensure!(
        res.status() == 200,
        "Сервер отклонил запрос. Проверь IP основного ПК и ключ."
    );
    Ok(res.json().await?)
}
async fn serve_admin(a: Arc<App>, n: Network, epoch: u64) -> Result<()> {
    let id: Identity = read(Path::new(IDENT))?;
    ensure!(id.ticket.host == n.host, "Обнови ключ");
    let cfg = RustlsConfig::from_pem(id.ticket.cert.into_bytes(), id.private.into_bytes()).await?;
    let addr = SocketAddr::new(n.host.parse()?, ADMIN);
    let socket = std::net::TcpListener::bind(addr)?;
    socket.set_nonblocking(true)?;
    let api = Api {
        epoch,
        app: a.clone(),
        secret: id.ticket.key,
        peer: Some(n.pc.parse()?),
        local: String::new(),
    };
    let r = Router::new().route("/api", post(endpoint)).with_state(api);
    a.run.lock().unwrap().admin = addr.to_string();
    axum_server::from_tcp_rustls(socket, cfg)
        .serve(r.into_make_service_with_connect_info::<SocketAddr>())
        .await?;
    Ok(())
}
async fn gate(a: Arc<App>, addr: SocketAddr, peer: Option<Ipv4Addr>) -> Result<()> {
    let listen = TcpListener::bind(addr).await?;
    relay(a, listen, peer, addr.port()).await
}
async fn relay(
    a: Arc<App>,
    listen: TcpListener,
    peer: Option<Ipv4Addr>,
    java_port: u16,
) -> Result<()> {
    let addr = listen.local_addr()?;
    a.run.lock().unwrap().listeners.push(addr.to_string());
    let mut links = JoinSet::new();
    loop {
        tokio::select! {
        Some(_)=links.join_next(), if !links.is_empty()=>{},
        pair=listen.accept()=>{
        let (mut stream,from)=pair?;
        let IpAddr::V4(ip)=from.ip() else{continue};
        if !peer.map_or_else(||is_ts(ip),|p|ip==p)||links.len()>=64{continue}
        a.record(format!("Игровое подключение · {ip}"));
        links.spawn(async move{
        if let Ok(mut j)=TcpStream::connect((Ipv4Addr::LOCALHOST,java_port)).await{
        let _=j.set_nodelay(true);let _=stream.set_nodelay(true);
        let _=tokio::io::copy_bidirectional(&mut stream,&mut j).await;
        }
        });
        }}
    }
}
pub async fn supervisor(a: Arc<App>) {
    let mut admin: Option<tokio::task::JoinHandle<()>> = None;
    let mut gates: std::collections::BTreeMap<
        SocketAddr,
        (Option<Ipv4Addr>, tokio::task::JoinHandle<()>),
    > = Default::default();
    let mut previous = Value::Null;
    loop {
        #[cfg(target_os = "macos")]
        let verified = mac_tail_ip().await;
        #[cfg(not(target_os = "macos"))]
        let verified = None;
        let dev = detect(verified);
        let (n, port, epoch) = {
            let mut r = a.run.lock().unwrap();
            r.devices = dev.clone();
            (
                r.net.clone(),
                if r.status == "online" { r.port } else { 0 },
                r.epoch,
            )
        };
        let valid = valid_lan(&n, &dev).is_ok();
        let current = json!([n.host, n.pc, n.manage, valid, epoch]);
        if previous != current {
            if let Some(h) = admin.take() {
                h.abort();
                let _ = h.await;
            }
            previous = current;
            a.run.lock().unwrap().admin.clear()
        }
        if n.manage && valid && admin.as_ref().is_none_or(|h| h.is_finished()) {
            let b = a.clone();
            let cfg = n.clone();
            admin = Some(tokio::spawn(async move {
                if let Err(e) = serve_admin(b.clone(), cfg, epoch).await {
                    b.run.lock().unwrap().admin.clear();
                    b.warn(format!("Управление · {e}"))
                }
            }))
        }
        let mut want = std::collections::BTreeMap::new();
        if port > 0 {
            if n.game && valid {
                want.insert(
                    SocketAddr::new(n.host.parse().unwrap(), port),
                    Some(n.pc.parse().unwrap()),
                );
            }
            if n.tail {
                for i in dev["tail"].as_array().unwrap() {
                    if let Ok(ip) = txt(i, "ip").parse() {
                        want.insert(SocketAddr::new(ip, port), None);
                    }
                }
            }
        }
        gates.retain(|addr, (peer, h)| {
            if h.is_finished() || want.get(addr) != Some(peer) {
                h.abort();
                a.run
                    .lock()
                    .unwrap()
                    .listeners
                    .retain(|s| *s != addr.to_string());
                false
            } else {
                true
            }
        });
        for (addr, peer) in want {
            gates.entry(addr).or_insert_with(|| {
                let b = a.clone();
                (
                    peer,
                    tokio::spawn(async move {
                        if let Err(e) = gate(b.clone(), addr, peer).await {
                            b.warn(format!("Игра · {addr} · {e}"))
                        }
                    }),
                )
            });
        }
        tokio::time::sleep(Duration::from_secs(2)).await
    }
}
fn tailscale() -> std::process::Command {
    #[cfg(target_os = "macos")]
    {
        let app = "/Applications/Tailscale.app/Contents/MacOS/Tailscale";
        if Path::new(app).is_file() {
            let mut cmd = std::process::Command::new(app);
            cmd.env("TAILSCALE_BE_CLI", "1");
            return cmd;
        }
    }
    if cfg!(windows) {
        std::process::Command::new(r"C:\Program Files\Tailscale\tailscale.exe")
    } else {
        std::process::Command::new("tailscale")
    }
}
// utun is shared by many different VPNs. Never bind to one based on the subnet alone.
#[cfg(target_os = "macos")]
async fn mac_tail_ip() -> Option<Ipv4Addr> {
    let candidates = if_addrs::get_if_addrs().ok()?;
    if !candidates
        .iter()
        .any(|i| i.name.starts_with("utun") && matches!(i.ip(), IpAddr::V4(ip) if is_ts(ip)))
    {
        return None;
    }
    let mut cmd = tokio::process::Command::from(tailscale());
    cmd.args(["ip", "-4"]).kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(2), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    std::str::from_utf8(&out.stdout).ok()?.trim().parse().ok()
}
fn cli(args: &[&str], seconds: u64) -> Result<std::process::Output> {
    let mut raw = tailscale();
    hidden(&mut raw);
    let mut command = tokio::process::Command::from(raw);
    command.args(args).kill_on_drop(true);
    tokio::runtime::Handle::current().block_on(async {
        tokio::time::timeout(Duration::from_secs(seconds), command.output())
            .await
            .context("Tailscale не ответил вовремя")?
            .context("Не найден CLI Tailscale")
    })
}
pub fn diagnose(a: &App) -> Value {
    let (active, enabled, port, dev, listeners) = {
        let r = a.run.lock().unwrap();
        (
            r.status == "online",
            r.net.tail,
            r.port,
            r.devices.clone(),
            r.listeners.clone(),
        )
    };
    let local = active
        && port > 1023
        && std::net::TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
            Duration::from_secs(1),
        )
        .is_ok();
    let mut info = tails()
        .unwrap_or_else(|e| json!({"state":"Недоступно","problem":e.to_string(),"peers":[]}));
    let ip = txt(&info, "ip");
    let bound = enabled
        && dev["tail"]
            .as_array()
            .is_some_and(|ds| ds.iter().any(|d| d["ip"] == ip))
        && listeners.contains(&format!("{ip}:{port}"));
    let ready = info["state"] == "Running" && local && bound;
    let hint = if !enabled {
        "Игровой доступ через Tailscale выключен в настройках сервера."
    } else if info["state"] != "Running" {
        "Проверь вход в Tailscale и работу службы на сервере."
    } else if !active {
        "Дождись статуса «Работает». Костёр открывает игровой адрес после запуска мира."
    } else if !local {
        "Java не отвечает на локальном игровом порту. Проверь консоль и server-port."
    } else if !bound {
        "Костёр не слушает игровой порт на адресе Tailscale. Проверь интерфейс и ошибки привязки порта."
    } else {
        "Minecraft отвечает, Костёр слушает адрес Tailscale. Если друг не входит, проверь Share, правила Tailscale и входящий TCP на стороне сервера."
    };
    info["check"] = json!({"active":active,"enabled":enabled,"port":port,"local":local,"bound":bound,"ready":ready,"hint":hint,"at":now()});
    info
}
pub fn ping(ip: &str) -> Result<Value> {
    let dest = ip.parse::<Ipv4Addr>()?;
    ensure!(
        is_ts(dest)
            && tails()?["peers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["ip"] == ip),
        "Устройство отсутствует в Tailscale"
    );
    let output = cli(&["ping", "--c", "3", "--timeout", "2s", ip], 10)?;
    let text = String::from_utf8_lossy(&output.stdout);
    let re = regex::Regex::new(r"([0-9.]+)ms")?;
    let samples: Vec<_> = text
        .lines()
        .filter_map(|line| {
            let ms = re.captures(line)?;
            let via = if line.contains("DERP") {
                "DERP"
            } else if line.contains("peer-relay") {
                "Peer Relay"
            } else if line.contains(" via ") {
                "Direct"
            } else {
                "Ответ"
            };
            Some(format!("{via} · {} мс", &ms[1]))
        })
        .collect();
    Ok(json!(if samples.is_empty() {
        "Нет ответа".to_owned()
    } else {
        samples.join(" → ")
    }))
}
fn ipv4(peer: &Value) -> Option<&str> {
    peer["TailscaleIPs"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .find(|s| s.parse::<Ipv4Addr>().is_ok_and(is_ts))
}
pub fn tails() -> Result<Value> {
    let o = cli(&["status", "--json"], 5)?;
    ensure!(o.status.success(), "Проверь службу Tailscale");
    let v: Value = serde_json::from_slice(&o.stdout)?;
    let mut list = vec![];
    if let Some(peers) = v["Peer"].as_object() {
        for p in peers.values() {
            let Some(ip) = ipv4(p) else { continue };
            let route = if p["Active"] != true {
                "—".into()
            } else if !txt(p, "CurAddr").is_empty() {
                "Direct".into()
            } else if !txt(p, "PeerRelay").is_empty() {
                "Peer Relay".into()
            } else {
                format!("DERP {}", txt(p, "Relay"))
            };
            list.push(json!({"name":p["HostName"],"ip":ip,"online":p["Online"],"route":route,"rx":p["RxBytes"],"tx":p["TxBytes"]}))
        }
    }
    Ok(json!({"state":v["BackendState"],"ip":ipv4(&v["Self"]).or_else(||ipv4(&v)),"peers":list}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn peer_address() {
        assert_eq!(
            ipv4(&json!({"TailscaleIPs":["::1","10.0.0.2","100.65.1.5"]})),
            Some("100.65.1.5")
        );
        assert!(ipv4(&json!({"TailscaleIPs":["127.0.0.1"]})).is_none());
    }
    #[test]
    fn protected_ticket() {
        let b = token().into_bytes();
        let encoded = protect(b.clone(), true).unwrap();
        #[cfg(windows)]
        assert_ne!(encoded, b);
        assert_eq!(protect(encoded, false).unwrap(), b);
    }
    #[tokio::test]
    async fn lan_relay() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let app = Arc::new(App {
            run: Mutex::new(Run::default()),
            client: false,
            actions: Mutex::new(()),
            quit: Default::default(),
        });
        let java = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let front = listener.local_addr().unwrap();
        let relay = tokio::spawn(relay(
            app.clone(),
            listener,
            Some(Ipv4Addr::LOCALHOST),
            java.local_addr().unwrap().port(),
        ));
        tokio::time::timeout(Duration::from_secs(4), async {
            while app.run.lock().unwrap().listeners.is_empty() {
                tokio::task::yield_now().await
            }
            let mut c = TcpStream::connect(front).await.unwrap();
            c.write_all(b"game").await.unwrap();
            let (mut dst, _) = java.accept().await.unwrap();
            let mut b = [0; 4];
            dst.read_exact(&mut b).await.unwrap();
            assert_eq!(&b, b"game");
            dst.write_all(b"pong").await.unwrap();
            c.read_exact(&mut b).await.unwrap();
            assert_eq!(&b, b"pong");
        })
        .await
        .unwrap();
        relay.abort();
    }
}
