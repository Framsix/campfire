use super::*;
const SC: &str = "config/servercore/config.yml";
const IC: &str = "config/incontrol/spawner.json";
fn read_conf(p: &Pack, name: &str) -> Result<String> {
    let path = inside(&p.dir, name)?;
    ensure!(path.metadata()?.len() < 2_000_000, "Слишком большой конфиг");
    Ok(fs::read_to_string(path)?)
}
fn pattern() -> regex::Regex {
    regex::Regex::new(r#"(?m)^([ \t]*- category: ['"]?MONSTER['"]?[ \t]*\r?\n[ \t]*mobcap: )(\d+)([ \t]*\r?\n[ \t]*spawn-interval: )(\d+)"#).unwrap()
}
pub fn view(p: &Pack, jars: &[String]) -> Value {
    let has = |prefix: &str| {
        jars.iter()
            .any(|j| j.to_ascii_lowercase().starts_with(prefix))
    };
    let mut out = json!({"spark":has("spark-"),"chunky":has("chunky-"),"scFound":has("servercore-"),"icFound":has("incontrol-")});
    if has("servercore-forge-1.5.2+")
        && let Ok(text) = read_conf(p, SC)
        && let Some(c) = pattern().captures(&text)
    {
        out["sc"] = json!({"cap":c[2].parse::<u32>().ok(),"interval":c[4].parse::<u32>().ok()});
    }
    if has("incontrol-1.20-9.5.0.")
        && let Ok(text) = read_conf(p, IC)
        && let Ok(rules) = serde_json::from_str::<Vec<Value>>(&text)
    {
        out["ic"] = json!(rules)
    }
    out
}
pub fn change(p: &Pack, req: &Value) -> Result<()> {
    let state = p.view()?;
    let pl = &state["plugins"];
    let (file, value) = if req["type"] == "sc" {
        ensure!(
            !pl["sc"].is_null() && pl["sc"] == req["initial"],
            "Обнови настройки ServerCore"
        );
        let cap = num(req, "cap", 1, 500)?;
        let interval = num(req, "interval", 1, 1200)?;
        let body = read_conf(p, SC)?;
        ensure!(
            pattern().captures_iter(&body).count() == 1,
            "Неоднозначный YAML"
        );
        (
            SC,
            pattern()
                .replace(&body, |c: &regex::Captures| {
                    format!("{}{}{}{}", &c[1], cap, &c[3], interval)
                })
                .into_owned(),
        )
    } else {
        ensure!(
            !pl["ic"].is_null() && pl["ic"] == req["initial"],
            "Обнови настройки In Control"
        );
        let mut rules = pl["ic"].clone();
        let index = num(req, "index", 0, 2000)? as usize;
        let v = req["chance"].as_f64().context("Укажи шанс")?;
        ensure!(
            (0.0..=1.0).contains(&v) && rules[index]["persecond"].is_number(),
            "Допустимый шанс от 0 до 1"
        );
        rules[index]["persecond"] = json!(v);
        (IC, serde_json::to_string_pretty(&rules)?)
    };
    let f = inside(&p.dir, file)?;
    atomic(&f.with_extension("koster-prev"), read_conf(p, file)?)?;
    atomic(&f, value)
}
