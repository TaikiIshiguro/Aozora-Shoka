//! 青空文庫サーバへの HTTP アクセス。連続アクセスを避けるため 1 秒間隔で直列に行う。

use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const INTERVAL: Duration = Duration::from_millis(1000);

pub struct Net {
    client: reqwest::Client,
    last: Mutex<Option<Instant>>,
}

/// 取得を許可する URL か（青空文庫のサーバのみ）
pub fn allowed(url: &str) -> bool {
    url.starts_with("https://www.aozora.gr.jp/") || url.starts_with("http://www.aozora.gr.jp/")
}

impl Net {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .user_agent(concat!("AozoraShoka/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(60))
            .build()
            .expect("HTTP クライアントの初期化に失敗");
        Net { client, last: Mutex::new(None) }
    }

    pub async fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        if !allowed(url) {
            return Err(format!("青空文庫以外のサイトからは取得できません: {url}"));
        }
        let url = url.replacen("http://", "https://", 1);
        let mut last = self.last.lock().await;
        if let Some(t) = *last {
            let wait = INTERVAL.saturating_sub(t.elapsed());
            if !wait.is_zero() {
                tokio::time::sleep(wait).await;
            }
        }
        let result = async {
            let resp = self.client.get(&url).send().await.map_err(|e| format!("通信に失敗しました: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("取得に失敗しました（{}）: {url}", resp.status()));
            }
            resp.bytes().await.map(|b| b.to_vec()).map_err(|e| format!("受信に失敗しました: {e}"))
        }
        .await;
        *last = Some(Instant::now());
        result
    }
}

/// base の URL から相対パスを解決する
pub fn join_url(base: &str, rel: &str) -> String {
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return rel.to_string();
    }
    let (origin, path) = match base.find("://").and_then(|i| base[i + 3..].find('/').map(|j| i + 3 + j)) {
        Some(p) => (&base[..p], &base[p..]),
        None => return rel.to_string(),
    };
    let mut segs: Vec<&str> = path.split('/').collect();
    segs.pop(); // ファイル名
    if rel.starts_with('/') {
        segs.clear();
    }
    for part in rel.split('/') {
        match part {
            ".." => {
                if segs.len() > 1 {
                    segs.pop();
                }
            }
            "." | "" => {}
            p => segs.push(p),
        }
    }
    format!("{origin}{}", segs.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(
            join_url("https://www.aozora.gr.jp/cards/000879/files/128_15261.html", "../../../gaiji/1-85/1-85-25.png"),
            "https://www.aozora.gr.jp/gaiji/1-85/1-85-25.png"
        );
        assert_eq!(join_url("https://www.aozora.gr.jp/cards/1/files/a.html", "fig1.png"), "https://www.aozora.gr.jp/cards/1/files/fig1.png");
        assert!(allowed("https://www.aozora.gr.jp/x"));
        assert!(!allowed("http://attic.neophilia.co.jp/x"));
    }
}
