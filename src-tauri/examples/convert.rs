//! 開発用: 青空文庫のファイルを正規化 HTML に変換して出力する。
//! cargo run --example convert -- <入力(.html|.txt|.zip)> <出力.html>
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (input, output) = (&args[1], &args[2]);
    let t = std::time::Instant::now();
    let parsed = aozora_shoka_lib::convert_file_for_dev(std::path::Path::new(input)).expect("変換失敗");
    eprintln!("{} / {} / {}字 / {:?}", parsed.title, parsed.author, parsed.char_count, t.elapsed());
    std::fs::write(output, parsed.html).unwrap();
}
