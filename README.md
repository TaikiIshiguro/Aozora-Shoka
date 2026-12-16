# 青空書架（Aozora-Shoka）

青空文庫の作品を検索・ダウンロードして読める Windows 用読書アプリ（開発中）。

- 仕様: [docs/SPEC.md](docs/SPEC.md)
- 必要環境: Windows 10/11、WebView2 ランタイム

## 開発

```
npm install
npx tauri dev                 # 開発実行
npx tauri build --no-bundle   # 単体EXEを生成（src-tauri/target/release/aozora-shoka.exe）
```

データは EXE と同じフォルダの `AozoraShokaData/` に保存されます。
