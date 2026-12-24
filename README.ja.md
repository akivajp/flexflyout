# FlexFlyout

<img src="crates/flexflyout/assets/flexflyout.svg" alt="FlexFlyout のアイコン" width="96" align="right">

[![CI](https://github.com/akivajp/flexflyout/actions/workflows/ci.yml/badge.svg)](https://github.com/akivajp/flexflyout/actions/workflows/ci.yml) [![Release](https://img.shields.io/github/v/release/akivajp/flexflyout)](https://github.com/akivajp/flexflyout/releases/latest)

[English](README.md)

> **開発の初期段階です。** Windows 11 と KDE Plasma（Wayland）で動きます。GNOME への対応も予定しています。

音量を変えたときやメディアキーを押したときに、再生中の曲を画面の隅に表示する常駐ソフトです。Windows と Linux で動き、表示の位置・大きさ・見た目を細かく調整できます。

- 画面の隅に出る小さなパネル（以下、Flyout）には、ジャケット・曲名・アーティスト、シークバー、再生の操作ボタン（シャッフル・リピートを含む）、音量が並びます。数秒たつと消えます。
- 曲が変わったときは、ジャケット・曲名・アーティストだけの小さな表示を出します。クリックすると Flyout 全体を表示します。
- シークバーと音量バーは、クリックやドラッグで操作できます。音量は、バーの上でマウスのホイールを回しても変えられます。
- 長くて入りきらない曲名は、マウスを乗せている間、横に流れて最後まで読めます。
- ピン留めすると表示したままになり、ドラッグで好きな位置へ動かせます。その位置を次回からの表示位置にすることもできます。

<p align="center"><img src="docs/images/demo-ja.gif" alt="動いている Flyout: 音量を上げるとすべり込み、音量バーの上のホイールでさらに上げ、プレーヤーのボタンで「自動・mpv・Radio」の一覧から mpv を選ぶ。続いて新しい曲で小さな表示が出て、クリックすると Flyout 全体になる" width="460"></p>

画面の大きさやモニターの構成は人によって違うので、次の項目を調整できます。

- **大きさ**: 表示全体の拡大率
- **位置**: 画面の9か所から選び、ピクセル単位で微調整
- **表示先のモニター**: メインのモニター、マウスポインターのあるモニター、番号で指定したモニター
- **表示時間**と**不透明度**
- **見た目**: 配色（ダーク・ライト、またはシステムに合わせる。KDE Plasma では Plasma の配色の色を使う）、アクセントカラー（システムの色にもできる）、角の丸み、横幅（長い曲名用）、表示する項目（ジャケット・シークバー・シャッフルとリピート・音量。減らすと Flyout が小さくなる）
- **OS 標準の音量表示**（Windows・KDE Plasma）: 残して重ならない位置に Flyout を表示するか、消すか
- **全画面のアプリ**: 全画面のゲームや動画の上にも表示するか、そのモニターには表示しないか
- **対象のプレーヤー**: 再生中のものに自動で切り替えるか、1つに固定するか（Spotify だけ、など）。Flyout のプレーヤーのボタンか設定ウィンドウで選ぶ
- **曲が変わったとき**: 小さな表示（位置と大きさは Flyout と別にもできる）、Flyout 全体、表示しない、のどれか

<p align="center"><img src="docs/images/settings-ja.png" alt="設定ウィンドウと、変更を反映して表示された Flyout" width="640"></p>

<sub>スクリーンショットと動画は Linux で見本の曲を流して撮ったものです。Windows 11 でも Flyout の見た目は同じです。</sub>

## 対応する環境

| 環境 | 状況 |
|---|---|
| Windows 11 | 公開中（x86_64・ARM64） |
| Linux — KDE Plasma（Wayland） | 公開中（x86_64・ARM64）。sway・Hyprland など、layer-shell に対応するほかの環境でも動く |
| Linux — GNOME（Wayland） | 予定（FlexFlyout から受け取った内容を表示する、小さな GNOME Shell 拡張として） |
| macOS | 将来の候補 |

ARM64 版は、CI が ARM64 のマシンでビルドし、起動してデモが表示されるところまで確認しています。ARM64 の PC ではまだ試せていないので、動作の報告を歓迎します。

## インストール（Windows 11）

[Microsoft Store](https://apps.microsoft.com/detail/9p6kdqx7jzs4) からのインストールをおすすめします。署名済みなので SmartScreen の警告が出ず、更新も自動で届きます。この場合、設定とログは専用のフォルダー（`%LOCALAPPDATA%\Packages\C2B504BA.FlexFlyout_1raghr5p0ryyw\LocalState`）に置かれ、アンインストールすると消えます。

Store 版は、コマンドラインから winget でもインストールできます。

```powershell
winget install flexflyout
```

または、[Scoop](https://scoop.sh) で [akivajp のバケット](https://github.com/akivajp/scoop-bucket) からインストールすると、スタートメニューにも追加されます。更新は `scoop update flexflyout` です（先に、タスクトレイのアイコンから FlexFlyout を終了してください）。

```powershell
scoop bucket add akivajp https://github.com/akivajp/scoop-bucket
scoop install akivajp/flexflyout
```

以前に定義ファイル（マニフェスト）の URL からインストールした場合は、更新が届くように、バケットの README の手順でバケットに切り替えてください。

または、[Releases](https://github.com/akivajp/flexflyout/releases) のページから `flexflyout-<バージョン>-x86_64-pc-windows-msvc.zip`（Arm 版の Windows は `aarch64-pc-windows-msvc`）をダウンロードし、好きな場所に展開して `flexflyout.exe` を起動します（チェックサムは `SHA256SUMS`）。まだコード署名をしていないため、初回に Windows SmartScreen の警告が出ることがあります。**詳細情報** → **実行** を選んでください。

FlexFlyout は通知領域（タスクトレイ）に常駐し、アイコンにマウスを乗せると再生中の曲名が出ます。アイコンのメニューから、Flyout の表示、設定ウィンドウ、**Windows の起動時に開始** の切り替え、終了を選べます。起動すると Flyout を一度表示し、初めての起動では設定ウィンドウも開きます。動いているときにもう一度起動すると、設定ウィンドウが開きます。設定は `%APPDATA%\flexflyout\config.toml` に保存され、手で書き換えることもできます（保存して1秒以内に反映）。`flexflyout --help` でコマンドラインのオプションを、`flexflyout --demo` で見本の曲を表示できます。

### アンインストール

1. タスクトレイのメニューで **Windows の起動時に開始** のチェックを外し、FlexFlyout を終了します（Scoop の場合、チェックは自動で外れます）。
2. インストールした方法に合わせて削除します。
   - Store（winget）: ほかのアプリと同じようにアンインストールするか、`winget uninstall flexflyout`
   - Scoop: `scoop uninstall flexflyout`
   - zip: 展開したフォルダーを削除
3. 必要なら、設定とログも削除します: `%APPDATA%\flexflyout` と `%LOCALAPPDATA%\flexflyout`。

Windows 標準の音量表示を消す設定にしていた場合も、FlexFlyout を終了すれば元に戻ります。

## インストール（Linux）

layer-shell に対応した Wayland のデスクトップで動きます。対象は KDE Plasma、sway、Hyprland などで、GNOME と X11 では動きません。MPRIS に対応したプレーヤー（Spotify・ブラウザー・VLC・mpv-mpris を入れた mpv・Elisa など）の曲と、PipeWire または PulseAudio の音量を表示します。音量キーを押すと、音量が変わったことをきっかけに表示します。KDE Plasma では、音量キーとメディアキーを押したこと自体をきっかけにするので、音量が 0% や 100% のときも表示します。

Arch Linux とその派生（CachyOS・EndeavourOS・Manjaro）では、[`packaging/aur/flexflyout-bin/PKGBUILD`](packaging/aur/flexflyout-bin/PKGBUILD) を使うと、リリースのバイナリーをインストールでき、アプリケーションメニューにも項目が追加されます。

```sh
git clone https://github.com/akivajp/flexflyout.git
cd flexflyout/packaging/aur/flexflyout-bin && makepkg -si
```

Debian・Ubuntu とその派生（Kubuntu・KDE neon など）では、[Releases](https://github.com/akivajp/flexflyout/releases) のページから `flexflyout_<バージョン>-1_amd64.deb`（ARM64 は `arm64`）をダウンロードして、次のようにインストールします。メニューにも項目が追加されます。

```sh
sudo apt install ./flexflyout_*_amd64.deb
```

ほかのディストリビューション（glibc 2.35 以降）では、[Releases](https://github.com/akivajp/flexflyout/releases) のページから `flexflyout-<バージョン>-x86_64-unknown-linux-gnu.tar.gz`（ARM64 は `aarch64-unknown-linux-gnu`）をダウンロードし、`flexflyout` を `PATH` の通った場所に置きます。メニューにも追加する場合は、`flexflyout.desktop` を `~/.local/share/applications` に、`flexflyout.png` を `~/.local/share/icons/hicolor/256x256/apps` に置いてください。

メニューか `flexflyout` で起動します（動いているときにもう一度起動すると、設定ウィンドウが開きます）。KDE Plasma ではタスクトレイのアイコンも出て、メニューは Windows とほぼ同じです（自動起動の項目は **ログイン時に開始**）。設定は `~/.config/flexflyout/config.toml`、ログは `~/.local/state/flexflyout/` にあります。Windows と同じく、KDE Plasma 自身の音量表示と重ならないように表示するか、動いている間だけ消すかを選べます（消えるのは音量の表示だけで、明るさなどの表示は残ります）。

アンインストールするときは、**ログイン時に開始** のチェックを外し（または `~/.config/autostart/flexflyout.desktop` を削除し）、パッケージ（`sudo pacman -R flexflyout-bin`・`sudo apt remove flexflyout`）または置いたファイルを削除します。必要なら、設定の `~/.config/flexflyout` とログの `~/.local/state/flexflyout` も削除してください。

## 仕組み

- **再生中の曲の情報と操作**: Windows は System Media Transport Controls（SMTC）、Linux は MPRIS
- **音量**: Windows は Core Audio、Linux は PipeWire / PulseAudio
- **画面**: Rust と [egui](https://github.com/emilk/egui)。文字は OS のフォントで描くので、OS にフォントがあれば、韓国語・中国語・タイ語などの曲名も表示できる
- **表示言語**: 英語と日本語。翻訳は [Fluent](https://projectfluent.org) のファイルに分けてあり、ほかの言語も追加できる

## ソースからのビルド

[Rust](https://rustup.rs)（1.95 以降。Windows では、インストール時に案内される Visual Studio の C++ ビルドツールも）を用意して、次のようにビルドします。

```sh
git clone https://github.com/akivajp/flexflyout.git
cd flexflyout
cargo build --release
```

実行ファイルは `target/release/flexflyout`（Windows では `.exe`）です。Linux でも、開発用パッケージは要りません。`flexflyout --demo` を実行すると、プレーヤーがなくても見本の曲で表示を確認できます。

## 不具合の報告

[Issue](https://github.com/akivajp/flexflyout/issues) に、バージョン（設定ウィンドウの一番下に表示）、お使いの環境、起きたことを書いてください（日本語で構いません）。ログがあると調べやすくなります。場所は、Windows では `%LOCALAPPDATA%\flexflyout\flexflyout.log`（Store 版は上記の `LocalState` フォルダー）、Linux では `~/.local/state/flexflyout/flexflyout.log` です。ログには再生した曲名とアーティストが含まれるので、公開したくない部分は消してください。

## 開発の背景

Windows 10 では、音量の表示に、再生中の曲と再生の操作ボタンも出ていましたが、Windows 11 で無くなりました。代わりになるソフトは、最近の Windows 11 で動かなくなったものや、大きさと位置をほとんど調整できないものばかりで、Linux のデスクトップでは動きません。大きさと位置を自由に調整でき、Windows でも Linux でも使えるものとして、FlexFlyout を作っています。

## コード署名の方針

Windows 版のリリースは、[SignPath Foundation](https://signpath.org) によるコード署名を予定しています。それまでのリリースには署名がありません。承認後は、[SignPath.io](https://about.signpath.io) による無償のコード署名、[SignPath Foundation](https://signpath.org) の証明書を使います。

- **署名するもの**: Windows 版のリリースの zip に入っている `flexflyout.exe`。このリポジトリのタグのソースから GitHub Actions（[`release.yml`](.github/workflows/release.yml)）でビルドしたものだけです。ほかの場所でビルドしたものには署名せず、署名の依頼は毎回、手動で承認します。
- **体制**: [Akiva Miura（@akivajp）](https://github.com/akivajp) が作者・レビュー担当者・承認者を兼ねます。ほかの人からの変更はプルリクエストで受け、レビューしてから取り込みます。

### プライバシー

FlexFlyout は利用状況を送信しません。読み取るのは、メディアプレーヤーがシステムに知らせる情報（曲、ジャケット、再生位置）と音量、そして Flyout を表示するきっかけになる音量キーとメディアキーだけです。キーは、Windows ではキーボードのフックで、KDE Plasma では Plasma のショートカットの通知で検知し、ほかのキーは記録も保存もしません。設定とログは手元の PC にだけ置かれます。

ネットワークへの接続:

- **新しいバージョンの確認**: 1日1回、GitHub（`api.github.com`）に最新のリリースを問い合わせ、新しいバージョンがあればタスクトレイのメニューと通知で知らせます。ダウンロードやインストールはしません。送られるのは、Web へのアクセスで必ず伝わる IP アドレスと、アプリのバージョンだけです。設定ウィンドウの「新しいバージョンを確認する」か、設定ファイルの `check_updates = false` で止められます。
- **ジャケット**（Linux）: プレーヤーがジャケットを Web のアドレスで渡した場合（Spotify など）、そのアドレスから画像を取得します。

Microsoft Store 版は、更新が Store から届くので、新しいバージョンの確認をしません。そのため、Windows ではネットワークに一切接続しません。

## ライセンス

次のどちらかを選んで使えます。

- Apache License, Version 2.0（[LICENSE-APACHE](LICENSE-APACHE)）
- MIT ライセンス（[LICENSE-MIT](LICENSE-MIT)）
