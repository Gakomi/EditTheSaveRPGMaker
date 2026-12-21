//! Translation receives display strings only. It never has access to a save.
use futures_util::{stream, StreamExt};
use reqwest::Client;
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::Path,
    time::Duration,
};
use tokio::{sync::Mutex, time};

const ENDPOINT: &str = "https://translate.googleapis.com/translate_a/t?client=gtx&sl=auto&tl=en";
const MAX_LABELS: usize = 100;
const MAX_UNITS: usize = 4500;
const REQUEST_GAP: Duration = Duration::from_millis(150);
type Translations = HashMap<String, String>;

// Serialize cache updates from overlapping opens. Batches within one lookup
// share the client and a rate limit; slow requests may overlap.
static LOOKUP: Mutex<()> = Mutex::const_new(());

#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn translate_labels(
    app: tauri::AppHandle,
    labels: Vec<String>,
) -> Result<Translations, String> {
    use tauri::Manager;
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    translate(&dir, labels, ENDPOINT).await
}

fn candidate(label: &str) -> bool {
    // Skip English with typographic punctuation, formatting codes and icons.
    label.chars().any(|c| !c.is_ascii() && c.is_alphabetic())
}

fn batches(labels: Vec<String>) -> Vec<Vec<String>> {
    let mut result = Vec::new();
    let mut batch = Vec::new();
    let mut units = 0;
    for label in labels {
        let length = label.encode_utf16().count();
        if length > MAX_UNITS {
            continue; // Leave oversized descriptions intact in the UI.
        }
        if batch.len() == MAX_LABELS || units + length > MAX_UNITS {
            result.push(std::mem::take(&mut batch));
            units = 0;
        }
        units += length;
        batch.push(label);
    }
    if !batch.is_empty() {
        result.push(batch);
    }
    result
}

fn save_cache(path: &Path, cache: &Translations) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut file, cache)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

async fn request(client: Client, url: &str, batch: Vec<String>) -> Result<Translations, String> {
    // One q per entry preserves boundaries even when the text contains
    // line breaks. With sl=auto each response row is [translation, language].
    let form: Vec<_> = batch.iter().map(|s| ("q", s)).collect();
    let response = client
        .post(url)
        .form(&form)
        .send()
        .await
        .map_err(|_| "Could not connect to Google Translate. Check your connection.")?;
    if !response.status().is_success() {
        return Err(format!(
            "Google Translate returned {}. Try again later.",
            response.status()
        ));
    }
    let rows = response
        .json::<Vec<(String, String)>>()
        .await
        .map_err(|_| "Unexpected Google Translate response.")?;
    if rows.len() != batch.len() {
        return Err("Incomplete Google Translate response.".into());
    }
    Ok(batch
        .into_iter()
        .zip(rows)
        .filter_map(|(source, (english, _))| {
            (!english.trim().is_empty()).then_some((source, english))
        })
        .collect())
}

async fn translate(dir: &Path, labels: Vec<String>, url: &str) -> Result<Translations, String> {
    let _guard = LOOKUP.lock().await;
    let path = dir.join("translation_cache.json");
    let mut cache: Translations = match fs::read(&path) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).map_err(|e| format!("Invalid translation cache: {e}"))?
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Translations::new(),
        Err(e) => return Err(format!("Cannot read translation cache: {e}")),
    };
    let mut result = Translations::new();
    let mut seen = HashSet::new();
    let mut missing = Vec::new();
    for label in labels {
        if !candidate(&label) || !seen.insert(label.clone()) {
            continue;
        }
        if let Some(english) = cache.get(&label) {
            result.insert(label, english.clone());
        } else {
            missing.push(label);
        }
    }
    if missing.is_empty() {
        return Ok(result);
    }

    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let mut interval = time::interval(REQUEST_GAP);
    interval.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
    let interval = Mutex::new(interval);
    let mut requests = stream::iter(batches(missing))
        .map(|batch| {
            let client = client.clone();
            let interval = &interval;
            async move {
                interval.lock().await.tick().await;
                request(client, url, batch).await
            }
        })
        .buffer_unordered(3);

    let mut changed = false;
    while let Some(response) = requests.next().await {
        match response {
            Ok(pairs) => {
                changed |= !pairs.is_empty();
                cache.extend(pairs.clone());
                result.extend(pairs);
            }
            Err(error) if result.is_empty() => return Err(error),
            // Return cached and completed entries offline or on rate limiting.
            Err(_) => break,
        }
    }
    if changed {
        save_cache(&path, &cache).map_err(|e| format!("Could not store translations: {e}"))?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    #[test]
    fn limits_size_and_filters_punctuation() {
        for s in ["回復薬", "물약", "Épée", "ключ"] {
            assert!(candidate(s));
        }
        for s in ["", "Potion…", "★ 100%", "Armor", "\\C[1]HP"] {
            assert!(!candidate(s));
        }
        let mut labels = vec!["薬".into(); 101];
        labels.push("力".repeat(MAX_UNITS));
        assert_eq!(
            batches(labels).iter().map(Vec::len).collect::<Vec<_>>(),
            [100, 1, 1]
        );
    }

    fn run(dir: &Path, url: &str, labels: &[&str]) -> Result<Translations, String> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(translate(
                dir,
                labels.iter().map(|s| s.to_string()).collect(),
                url,
            ))
    }

    fn server(response: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let task = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0; 1024];
            let body = loop {
                let count = socket.read(&mut chunk).unwrap();
                assert!(count > 0);
                buf.extend_from_slice(&chunk[..count]);
                let text = std::str::from_utf8(&buf).unwrap();
                if let Some((headers, body)) = text.split_once("\r\n\r\n") {
                    let length = headers
                        .to_lowercase()
                        .lines()
                        .find_map(|s| {
                            s.strip_prefix("content-length: ")
                                .map(|n| n.parse::<usize>().unwrap())
                        })
                        .unwrap();
                    if body.len() == length {
                        break body.to_owned();
                    }
                }
            };
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response.len(),
                response
            )
            .unwrap();
            body
        });
        (url, task)
    }

    #[test]
    fn deduplicates_and_reuses_cached_pairs_offline() {
        let dir = tempfile::tempdir().unwrap();
        let (url, task) = server(r#"[["Potion","ja"],["Restores\nHP","ja"]]"#);
        let labels = ["回復薬", "Potion", "回復薬", "体力\n回復"];
        let result = run(dir.path(), &url, &labels).unwrap();
        assert_eq!(task.join().unwrap().matches("q=").count(), 2);
        assert_eq!(result["回復薬"], "Potion");
        assert_eq!(result["体力\n回復"], "Restores\nHP");
        assert!(dir.path().join("translation_cache.json").is_file());
        assert_eq!(run(dir.path(), "offline", &labels).unwrap(), result);
        assert_eq!(
            run(dir.path(), "offline", &["回復薬", "剣"]).unwrap().len(),
            1
        );
    }

    #[test]
    fn never_cache_misaligned_responses() {
        let dir = tempfile::tempdir().unwrap();
        let (url, task) = server(r#"[["Potion","ja"]]"#);
        assert!(run(dir.path(), &url, &["回復薬", "剣"]).is_err());
        task.join().unwrap();
        assert!(!dir.path().join("translation_cache.json").exists());
    }

    #[test]
    #[ignore = "requires Google Translate access; sends synthetic text only"]
    fn live_batch() {
        let dir = tempfile::tempdir().unwrap();
        let labels: Vec<_> = (0..100).map(|i| format!("回復薬 {i}")).collect();
        let refs = labels.iter().map(String::as_str).collect::<Vec<_>>();
        let pairs = run(dir.path(), ENDPOINT, &refs).unwrap();
        assert_eq!(pairs.len(), 100);
        assert_ne!(pairs[&labels[0]], labels[0]);
    }
}
