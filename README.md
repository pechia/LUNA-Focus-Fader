# LUNA Focus Fader


https://github.com/user-attachments/assets/a349cc58-59d2-4c5c-af6c-3d0920dca16f




**言語 / Language:** [日本語](#日本語) | [English](#english)

---

<a id="日本語"></a>

**LUNA Focus Fader** は、Windows 向けの軽量なアプリ別オーディオミキサーです。  
開いているアプリごとの音量・ミュートを一覧で手早く操作でき、**アプリが裏（非アクティブ）に回ったときだけ自動で音量を下げる（DUCK）／ミュートする（MUTE）ことができます**。

ゲーム中に別ウィンドウで調べ物をするときや、複数アプリを行き来する作業中に「今見ていないアプリの音量だけすーっと下げたい」といった場面に向いています。

### 主な機能

- **アプリ別フェーダー & リアルタイム VU メーター**
  - 再生中・起動中のアプリの音声セッションを自動で一覧表示（システム音は除外）
  - アプリアイコン表示、縦フェーダー操作、ミュート切替、リアルタイムのレベルメーター
  - 各チャンネルの現在の音量が `%` で常時表示され、数値をクリックすると直接入力して音量を変更可能（DUCK／MUTE 中も実音量を表示）
  - パネル操作時に前面アプリからフォーカスを奪わない設計のため、ゲームを前面にしたまま音量調整が可能
- **既定出力デバイスの切替 & マスター音量操作**
  - パネル下部の `OUT` バーから Windows の既定出力デバイス切替・マスター音量調整・マスターミュートが可能
- **アプリごとのフォーカス連動（LINK / DUCK / MUTE）**
  - 新規アプリの初期状態は `LINK = OFF`（オンにしたアプリだけが自動連動の対象）
  - 裏に回ったときの動作は `DUCK`（5% 刻みで目標音量を指定）または `MUTE` の 2 種類
  - DUCK・MUTE・前面復帰の復元すべてに約 0.5 秒（500ms）の滑らかなフェードを適用（一瞬のウィンドウ切替による誤反応を防ぐ内部 180ms 待機付き）
- **アプリ別の Delay（待機時間）**
  - モード選択メニュー内の `Delay` から、裏に回ってから適用されるまでの待機時間（秒）をアプリごとに設定可能
  - アプリごとにオン／オフを切り替えられ、オフの間も秒数の設定は保持されたまま即時適用として動作
- **軽量な常駐**
  - 起動直後およびパネルを閉じている間は表示用の部品（WebView2）が自動で終了し、常駐メモリは **約 9 MB 以下**（起動直後は約 5〜6 MB）
  - パネルを閉じている間も Rust 本体の音量連動エンジンはそのまま稼働し、パネルの再表示は **約 0.4 秒**で完了
- **手動操作を邪魔しない設計**
  - 自動 DUCK／MUTE 中でもスライダーや数値入力で手動操作した場合は即座に優先し、ユーザーの操作に干渉しない
  - 異常終了時やミュート中のアプリ終了時も、次回起動時に自動で音量の復旧を試行
- **自動アップデート**
  - アプリ起動時に新しいバージョンを 1 回だけ確認（設定画面から ON / OFF の切替や手動確認も可能）
  - 更新があるときはヘッダーに通知ピルを表示（ピル右端の `×` でそのバージョンの通知だけ非表示にできます）
  - ピルをクリックして確認画面からダウンロードを実行すると、完了後に自動で再起動して適用
- **使い勝手とカスタマイズ**
  - ヘッダーの `[ ACTIVE | PAUSED ]` で自動連動を一時停止／再開（トレイメニューから 30 分／1 時間の時限一時停止にも対応）
  - ピン留めボタンで最前面固定の ON / OFF 切替（ピン OFF 時はパネル外クリックで自動的に格納）
  - グローバルホットキー（Stream Deck 等のマクロキーにも対応）
  - ベース色（黒／白）× アクセント色の **12 種ペアプリセットテーマ**
  - **日本語 / English** の UI 言語切替（初回起動時は OS の表示言語が英語の場合のみ英語を初期選択）

### 動作環境

- Windows 10 / Windows 11（64-bit）
- Microsoft Edge WebView2 Runtime（Windows 11 には標準搭載。インストーラー版は未導入時に自動取得）

### 入手方法

[GitHub Releases](https://github.com/pechia/LUNA-Focus-Fader/releases) から最新版をダウンロードしてください。

- **インストーラー版（おすすめ）**：`LUNA-Focus-Fader-v1.1.0-windows-x64-setup.exe`
  - 管理者権限不要（ユーザー単位でインストール）
  - スタートメニューの `LUNA` フォルダにアプリとアンインストーラーのショートカットを作成
- **ポータブル版**：`LUNA-Focus-Fader-v1.1.0-windows-x64-portable.zip`
  - 解凍して `focus-fader\LUNA Focus Fader.exe` を実行するだけで利用可能

> **初回起動時の Windows SmartScreen について**  
> 本アプリはコード署名証明書を付与していない個人開発ビルドのため、初回ダウンロード・実行時に「Windows によって PC が保護されました」と表示される場合があります。内容を確認のうえ、「詳細情報」→「実行」で起動してください。

### 使い方

1. アプリを起動するとシステムトレイに常駐します。トレイアイコンをクリックするとパネルが開きます。
2. 自動で音量を調整したいアプリの `LINK` ボタンをオンにします。
3. 下部のモードボタン（`DUCK` / `MUTE`）をクリックし、裏に回ったときの動作・`DUCK TO` の目標音量・必要に応じて `Delay`（ON / OFF・秒数）を設定します。
4. パネル右上のピンボタンで最前面固定の ON / OFF、歯車ボタンから設定画面（言語・テーマ・ホットキー・Windows 起動時の自動起動・アップデート確認）を開けます。
5. 自動調整を一時的に止めたいときは、ヘッダーの `PAUSED` またはトレイ右クリックメニューから一時停止できます。

### アップデート方法

#### v1.1.0 以降をお使いの場合

起動時に、新しいバージョンがないか自動で確認します。更新があると、パネル上部に「アップデートがあります」とピルでお知らせします。ピルを押して内容を確認し、「ダウンロードして再起動」を選ぶと、ダウンロード後に自動で再起動して更新が適用されます。設定画面から手動で確認することもできます。

ピル右端の × を押すと、そのバージョンのお知らせだけを消せます（更新自体は設定画面からいつでも実行できます）。

#### v1.0.0 からアップデートする場合

v1.0.0 にはアップデート機能が入っていないため、初回だけ手動で更新してください。Releases ページから最新の setup.exe をダウンロードしてそのままインストールすれば、上書き更新されます（設定は引き継がれます）。ポータブル版をお使いの場合は、新しい zip の中身に差し替えてください。

v1.1.0 以降は、上記の自動お知らせで更新できるようになります。

### アンインストール

- **インストーラー版**：スタートメニューの `LUNA` フォルダにある **Uninstall LUNA Focus Fader**（アンインストーラー）を実行してください。
  - アンインストーラー画面の「**アプリケーションデータを削除する**」にチェックを入れると、設定ファイルもあわせて削除されます。チェックを入れずにアンインストールすると設定ファイルは残り、再インストール時に引き継がれます。
- **ポータブル版**：解凍した `focus-fader` フォルダを削除してください。

### 免責事項

本ソフトウェアは「現状のまま（AS IS）」で提供されます。本ソフトウェアの使用または使用不能によって生じたいかなる損害についても、作者は一切の責任を負いません。ご自身の責任においてご利用ください。

### ライセンス

- 本ソフトウェアは **MIT License** のもとで公開されています。詳細は [LICENSE](./LICENSE) を参照してください。
- 使用しているサードパーティライブラリおよびコンポーネントのライセンス表記は [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md) を参照してください。

### LUNA について

**LUNA** (*Lightweight Utilities, Nimble & Attentive*) は、日常の PC 操作やゲーム環境をそっと快適にするための軽量 Windows ユーティリティ群のプロジェクト名です。LUNA Focus Fader はその公開ツール第 1 弾です。

---

<a id="english"></a>

**LUNA Focus Fader** is a lightweight per-app audio mixer for Windows.  
It lets you control volume and mute per running application from a compact tray drawer, and **automatically ducks or mutes selected apps whenever they move to the background**.

Ideal for gaming, streaming, or multitasking when you want background apps to smoothly fade down the moment you switch windows—and fade right back up when you return.

### Features

- **Per-App Faders & Real-Time VU Meters**
  - Automatically lists active application audio sessions (excluding Windows System Sounds)
  - App icons, vertical faders, per-app mute buttons, and real-time level meters
  - Each channel always displays its current live volume percentage; click the percentage to type an exact value directly (0–100%)
  - Non-activating panel design so adjusting sliders never steals focus from a foreground game
- **Default Output Device Switcher & Master Volume**
  - Switch the Windows default playback device, adjust master volume, and toggle master mute directly from the `OUT` footer bar
- **Focus-Linked Automation (`LINK` / `DUCK` / `MUTE`)**
  - Newly discovered apps default to `LINK = OFF` (opt-in per app)
  - Choose `DUCK` (configurable target volume in 5% steps) or `MUTE` when an app goes to the background
  - Smooth 500ms fade applied consistently to DUCK, MUTE, and foreground restore (with a 180ms internal debounce to ignore accidental flicker switches)
- **Per-App Delay**
  - Configure a background wait time (in seconds) per app inside the mode menu
  - Can be toggled ON/OFF per app, preserving your configured seconds while switched off (applying immediately until turned back on)
- **Ultra-Lightweight Residency**
  - While the panel is closed (and right after startup), the UI WebView2 component automatically shuts down, keeping resident memory **under ~9 MB** (~5–6 MB at startup)
  - The Rust audio automation engine continues running in the background, and reopening the panel takes only **~0.4 seconds**
- **Non-Intrusive Ownership & Recovery**
  - Respects manual mute and volume adjustments immediately without fighting the user, even while auto-ducked or auto-muted
  - Persists lightweight recovery markers so volume is restored on next launch after an unexpected exit or closing while muted
- **Automatic Updates**
  - Checks once on startup for a newer release (can be toggled ON/OFF or triggered manually from Settings)
  - When an update is available, a compact pill appears in the header (click `×` on the pill to dismiss the notice for that version)
  - Click the pill to review details, download the update, and automatically restart to apply it
- **Usability & Customization**
  - Quick `[ ACTIVE | PAUSED ]` toggle in the header plus timed pause options (30 min / 1 hour) in the tray menu
  - Pin button to keep the panel always on top (when unpinned, clicking outside hides the drawer)
  - Global hotkeys with key-capture support (compatible with Stream Deck / macro pads)
  - **12 Base × Accent pair themes** (Dark or Light base paired with accent colors)
  - **Japanese / English** UI language switch (auto-selects English on first launch if Windows UI language is English)

### System Requirements

- Windows 10 / Windows 11 (64-bit)
- Microsoft Edge WebView2 Runtime (pre-installed on Windows 11; downloaded automatically by the installer if missing)

### Download

Download the latest release from [GitHub Releases](https://github.com/pechia/LUNA-Focus-Fader/releases):

- **Installer (Recommended):** `LUNA-Focus-Fader-v1.1.0-windows-x64-setup.exe`
  - Per-user installation (no administrator privileges required)
  - Creates app and uninstaller shortcuts inside the Start Menu `LUNA` folder
- **Portable:** `LUNA-Focus-Fader-v1.1.0-windows-x64-portable.zip`
  - Extract and run `focus-fader\LUNA Focus Fader.exe`

> **Note on Windows SmartScreen**  
> Because this indie release is currently unsigned, Windows SmartScreen may show a warning on first run. Click **More info** → **Run anyway** if you choose to proceed.

### Usage

1. Launch LUNA Focus Fader to start it in the system tray, then click the tray icon to open the panel.
2. Enable `LINK` on any app you want to automate.
3. Click the mode pill (`DUCK` / `MUTE`) below a channel to set the background behavior, `DUCK TO` percentage, and optional `Delay` (ON/OFF and seconds).
4. Use the pin button in the header to keep the panel on top, or the gear button to open Settings (Language, Theme, Hotkeys, Launch at startup, Update checks).
5. Use `PAUSED` in the header or the tray right-click menu whenever you want to pause automation temporarily.

### How to update

#### If you are on v1.1.0 or later

The app checks for a new version once at startup. When an update is available, a pill appears at the top of the panel. Click it to review the update, then choose "Download and restart" — the app downloads the update and restarts automatically to apply it. You can also check manually from the Settings screen.

The × at the right end of the pill dismisses the notice for that version only. You can still update at any time from the Settings screen.

#### If you are updating from v1.0.0

v1.0.0 does not include the updater, so the first update is manual. Download the latest setup.exe from the Releases page and install it over your existing installation — your settings are kept. If you use the portable build, replace the files with the contents of the new zip.

From v1.1.0 onward, updates arrive through the in-app notice described above.

### Uninstall

- **Installer:** Run **Uninstall LUNA Focus Fader** from the `LUNA` folder in the Start Menu.
  - Checking **"Delete the application data"** in the uninstaller also removes your settings. Leaving it unchecked preserves your settings so they carry over if you reinstall later.
- **Portable:** Delete the extracted `focus-fader` folder.

### Disclaimer

This software is provided **"AS IS"**, without warranty of any kind. The author shall not be liable for any damages arising from the use or inability to use this software. Use at your own risk.

### License

- Licensed under the **MIT License**. See [LICENSE](./LICENSE) for details.
- Third-party library and component notices are listed in [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md).

### About LUNA

**LUNA** (*Lightweight Utilities, Nimble & Attentive*) is a personal collection of lightweight Windows utilities designed to make everyday desktop and gaming workflows quieter and smoother. LUNA Focus Fader is the first public release in the LUNA series.
