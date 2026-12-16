//! 開発用: 作品リストの取得 → 検索 → ダウンロードを Tauri なしで試す。
//! cargo run --example fetch -- <保存先フォルダ> <検索語>
use aozora_shoka_lib::dev::*;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let root = std::path::PathBuf::from(&args[1]);
    let net = Net::new();
    let t = std::time::Instant::now();
    let zip = net.get(LIST_URL).await.expect("作品リストの取得");
    let csv = catalog_csv_from(&zip).unwrap();
    let cat = Catalog::from_csv(&csv, 0).unwrap();
    println!("作品リスト: {}作品 ({:?})", cat.works.len(), t.elapsed());
    let r = cat.search(&args[2], "", "", 5);
    for w in &r.works {
        println!("  {} {} / {} [{}]", w.id, w.title, w.authors(), w.kana);
    }
    let lib = Library { root };
    let w = &r.works[0];
    let t = std::time::Instant::now();
    let meta = download(&net, &cat, &lib, &w.id).await.expect("ダウンロード");
    println!("取得: {} / {} / {}字 / {} ({:?})", meta.title, meta.author, meta.char_count, meta.format, t.elapsed());
}
