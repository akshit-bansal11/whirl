<!-- source: sha256:c39565116053 -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">マウスポインターの位置に開く、Windows・macOS・Linux 向けの円形メニュー。アプリを開き、コマンドを実行し、選択したテキストを操作し、ファイルを変換します。</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="最新リリース"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="総ダウンロード数"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="ライセンス"></a>
<img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational" alt="対応環境: Windows、macOS、Linux">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="ウェブサイト"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">AI の助けを借りて翻訳されています。最新版は<a href="../../README.md">英語の README</a>です。</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="Whirl のホイール: アプリ、フォルダー、コマンドなどを配置でき、1～10 個の項目が円全体を埋めます。"></p>

## Whirl を使う理由

よく使うものは、ポインターがどこにあっても、キー一つと一動作の距離です。**Alt+Q**（Mac では **Option+Q**）を押し続け、指して、離します。ドラッグ中のファイルは、同じホイール上で、自分のコンピューターの中で別の形式に変換できます。

## 機能

- アプリ、ファイル、フォルダー、Web サイトを開き、コマンドを実行し、ショートカットキーを送れます。
- ホイールには 1〜10 個の項目があり、円全体を埋めます。項目は最大 10 個を開け、そのそれぞれが 3 段目に最大 5 個を持てます。
- 数字の 1〜9 と 0 で 10 か所を選べます。
- 内蔵コンバーター: ファイルを形式の上にドラッグします。
- 選択テキスト用の別のホイールと、指定したアプリごとのホイール。
- 3 種類の線の太さのアイコン、自分のアイコン、Web サイトのアイコン。Windows と macOS ではアプリのアイコンも使えます。
- ホイールそのものがエディターになる設定画面と、フォント・サイズ・アイコンの太さを決める **Look**（外観）。

<details>
<summary><b>機能の詳細</b></summary>

- マウスでもキーボードでも使えます。入力すると検索します。
- 日常用ホイールは最大 8 個で Page Up と Page Down で切り替え、アプリ専用ホイールは最大 32 個です。Windows には VS Code 用ホイールが付属します。
- Restart（再起動）のように取り消しにくい操作は、押し続けている間にだけ実行されます。
- 自分のアイコンは SVG ファイル、貼り付けた SVG コード、画像から作れます。
- Rust 製です。ホイールは Whirl 自身が描くため、Web エンジンは入っていません。

</details>

<p align="center"><img src="../../assets/editor.png" width="720" alt="Windows の設定画面: ホイールそのものがエディターです。"></p>

<p align="center"><img src="../../assets/look.png" width="390" alt="Windows の Look: フォント、文字サイズ、ホイールサイズ、アイコンのサイズと太さ、ホイールのプレビュー。"> <img src="../../assets/converter.png" width="390" alt="JPG 画像用のコンバーターホイールと変換できる形式。"></p>

GitHub の Windows マシンで commit `4739d12` を計測: インストーラー 8.5 MB（8,468,848 バイト）、インストール後 30.3 MB（30,301,409 バイト）、待機時の専有メモリ 5.1 MB、ホイールは 17.6 ms で開きます（11 回の中央値。起動後の初回は 85.5 ms）。お使いの PC では値が変わります。macOS と Linux の計測値はありません。

## インストール

macOS 版と Linux 版は自動テストのみで確認しており、実機で人が確認したものではありません。3 つの OS の設定画面は同じで、ホイールそのものがエディターです。

### Windows

Whirl には 64 ビット版の Windows 10(バージョン 1607 以降)または Windows 11 が必要です。

1. [リリースページ](https://github.com/akshit-bansal11/whirl/releases/latest)から `Whirl-<version>-x64-setup.exe` をダウンロードします。
2. 実行します。インストーラーにはコード署名がないため、Windows に「**Windows によって PC が保護されました**」と表示されることがあります。これは、発行元が Windows に認識されていないという意味です。ファイルを信頼できる場合は、**詳細情報**、続いて **実行** を選んでください。

現在のユーザー専用にインストールされるため、管理者権限は求められません。インストール後は時計の横のシステムトレイに常駐します。アイコンをクリックするとホイールが開き、右クリックするとメニューが開きます。古いバージョンの Whirl が起動している場合は、インストール前にそのメニューから終了してください。

事前にファイルを確認したい場合は、同じリリースの `SHA256SUMS` にある行とハッシュ値を照合してください:

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

[GitHub CLI](https://cli.github.com) を使うと、このリポジトリでビルドされたファイルであることも確認できます:

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

### macOS

macOS 11 以降（Apple シリコンまたは Intel）が必要です。[リリースページ](https://github.com/akshit-bansal11/whirl/releases/latest)から `Whirl-<version>-macos-universal.dmg` を入手し、**Whirl** を**アプリケーション**にドラッグします。

Whirl は Apple の公証（notarization）を受けていないため、macOS はすぐには開きません。ファイルを信頼できる場合:

1. Whirl を開こうとして、警告を閉じます。Whirl をゴミ箱に入れないでください。
2. **システム設定**を開き、**プライバシーとセキュリティ**を開きます。
3. 下にスクロールして**このまま開く**をクリックし、**開く**をクリックします。

詳しくは [macOS への Whirl のインストール](../INSTALL-MACOS.md)。

### Linux

x64 と arm64 向けに `.deb`、`.rpm`、`.tar.gz` があります。X11 と、KDE Plasma・GNOME・sway の Wayland で動きます。Wayland ではまだ使えない操作があります。[Linux への Whirl のインストール](../INSTALL-LINUX.md)をご覧ください。

## クイックスタート

1. **Alt+Q** を押し続けます。ポインターの位置にホイールが開きます。
2. 項目を指すか、矢印キーを使うか、番号を押します（1〜9、10 番目は 0）。
3. 離すと選択します。クリックや **Enter** でも選べます。サブメニューのある項目は二つ目のリングを開きます。
4. 中央でキーを離すか、**Escape** を押すとホイールが閉じます。
5. テキストを選択して、もう一度 **Alt+Q** を押し続けてみてください。そのテキスト用のホイールが開きます。

これは **Quick** モードです。設定の **How to pick** で選べる **Manual** モードでは、**Alt+Q** を一度押してからクリックします。

すべてのキー操作は[ユーザーガイド](../USER-GUIDE.md#keys)に載っています。

## ドラッグして変換

1. ファイルマネージャーで一つ以上のファイルのドラッグを始めます。マウスボタンは押したままにします。
2. **Alt+Q** を押します。そのファイルを変換できる形式がホイールに表示されます。
3. マウスボタンを離して形式を選びます。Mac と、Wayland の Linux では、ホイールがファイルを認識できるよう、先にポインターを少し動かします。

新しいファイルは元のファイルと同じ場所に保存されます。元のファイルは変更されず、何も上書きされません。画像、PDF、動画、音声、字幕、文書、表計算、データ、アーカイブ、電子書籍、フォント、3D モデル、地図、連絡先、図面に対応しています。[対応形式の一覧](../USER-GUIDE.md#what-it-converts)と制限事項はユーザーガイドにあります。

## 画像をアップスケールする

Windows、macOS、x64 の Linux。PC 上で動く AI モデルで、画像の幅と高さを 2、4、8、16 倍にします。設定の **Add-ons**（アドオン）ページでモデルをダウンロードし、コンバーターホイールの **Edit**（編集）ページで **Upscale**（拡大）を選びます。Vulkan 対応のグラフィックカードが必要で、結果は最大 268 メガピクセルです。

## リンクからダウンロードする

リンクをドラッグして **Alt+Q** を押すと、ホイールが受け取ります。動画はリンクにある画質で MP4、WEBM、MKV として、音声だけを MP3、M4A、Opus として、または字幕を保存できます。yt-dlp を使い、設定の **Add-ons** ページでダウンロードします。ダウンロードする権利があるものだけを保存してください。多くのサイトは利用規約で禁止しています。

## 設定

トレイアイコン（Mac ではメニューバーのアイコン）のメニューから **Settings**（設定）を選びます。App、Website、Submenu（サブメニュー）などのタイルをホイールにドラッグするか、**Add item**（項目を追加）を押します。項目はドラッグで移動し、**Bin**（ごみ箱）に落とすと削除されます。ファイル、プログラム、Web リンクもホイールに落とせます。**General** ページの **Look** で、フォント、文字サイズ、ホイールサイズ、アイコンのサイズと太さを設定します。ショートカットの変更、**Start with Windows**（Windows と同時に起動。macOS と Linux では **Start at login**）、変換後ファイルの保存方法も設定できます。変更は自動で保存され、**Undo**（元に戻す）でホイールの変更を一つずつ戻せます。

Windows では初回起動時に、標準アイコンや丸だけのアプリ項目にそのアプリのアイコンが付きます。自分で選んだアイコンが置き換えられることはありません。

## ドキュメント

- [ユーザーガイド](../USER-GUIDE.md): できることの一覧。
- [アーキテクチャ](../ARCHITECTURE.md): Whirl の仕組み。
- [開発](../DEVELOPING.md): ビルド、テスト、リリース。
- [変更履歴](../../CHANGELOG.md): 各バージョンの内容。

## セキュリティとプライバシー

- アカウント不要、トラッキングなし。Whirl は自分自身を更新しません。ダウンロードツールには **Update**（更新）ボタンがあります。
- ファイルは自分のコンピューターで変換されます。アップロードされません。
- Whirl が自分でオンラインになるのは一つだけです。ホイールに置いた Web サイトのアイコンを、そのサイトから取得します。設定でオフにできます。
- アドオンが取得されるのは、**Download**（ダウンロード）か **Update** を押したときだけです。リンクの情報は、ホイールが受け取った後にだけ問い合わせます。
- 選択したテキストで **Search**（検索）を選ぶと、ブラウザーでそのテキストの Google 検索が開きます。
- `config.json` には、選択したときに実行されるコマンドが含まれます。信頼できない人からもらったファイルは使わないでください。

詳細と問題の報告方法は [SECURITY.md](../../SECURITY.md) にあります。

## アンインストール

macOS と Linux は上のインストールページをご覧ください。Windows の場合:

1. トレイアイコンを右クリックして **Quit**（終了）を選びます。
2. Windows の **設定** を開き、**アプリ**、**インストールされているアプリ** の順に進みます。
3. **Whirl** を見つけて **アンインストール** を選びます。

設定ファイルは残ります。これも削除したい場合は、`%APPDATA%\Whirl` フォルダーを削除してください。

## 貢献する

- バグや Whirl への要望: [Issue を作成](https://github.com/akshit-bansal11/whirl/issues/new/choose)してください。
- セキュリティ上の問題: [SECURITY.md](../../SECURITY.md) の手順に従って非公開で報告してください。
- コード: [CONTRIBUTING.md](../../CONTRIBUTING.md) をお読みください。参加者全員が[行動規範](../../CODE_OF_CONDUCT.md)に従います。

## サポート

Whirl は無料です。役に立ったと感じて金銭的に応援したい場合は、次の 3 つの方法があります。

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**: 世界中どこからでも。
- **[PayPal](https://paypal.me/AkshitBansal141)**: 世界中どこからでも。
- **UPI**: インド国内の UPI アプリから: `artistbansal2004@okaxis`

スター、バグ報告、あるいは誰かに紹介してもらうことも同じくらい励みになります。

## ライセンス

[MIT](../../LICENSE)。

## クレジット

- アイコンはプロジェクト独自のアイコンライブラリのもので、MIT ライセンスです。
- ウェブサイトの文字には [Geist と Geist Mono](https://github.com/vercel/geist-font) を SIL Open Font License 1.1 のもとで使用しています（[本文](../../site/fonts/LICENSE-Geist.txt)）。
- 変換機能では、無改変の [FFmpeg](https://ffmpeg.org) を GNU Lesser General Public License バージョン 2.1 以降のもとで使用しています。ソースコードは [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz) にあり、各リリースにも `Whirl-<version>-media-sources.zip` としてソースコードが含まれています。
- FFmpeg には他のライブラリが含まれ、それぞれのライセンスに従います。
- アドオンはインストーラーに含まれていません。設定からダウンロードします。内訳は yt-dlp（GPL-3.0-or-later）、QuickJS-NG（MIT）、Real-ESRGAN-ncnn-vulkan（MIT）、Real-ESRGAN のモデル（BSD-3-Clause）、Philip Hofmann の 4xHFA2k（CC BY 4.0、ncnn に変換）です。
- Linux では、H.264 動画は Cisco の OpenH264 ライブラリで作成します。これは **Add-ons** ページでダウンロードするアドオンです。OpenH264 Video Codec provided by Cisco Systems, Inc. ライセンスは BSD で、個人的かつ無償の利用には Cisco の H.264 特許ライセンスが適用されます。
- その他のライセンスは、Whirl と一緒にインストールされる `THIRD-PARTY-NOTICES.txt` に記載されています。トレイメニューの **Licences**（ライセンス）から開けます。
- Whirl は Kando と Arc に着想を得ています。両者、Microsoft、Apple とは無関係で、その推奨も受けていません。Windows は Microsoft、macOS は Apple、Linux は Linus Torvalds の商標です。
