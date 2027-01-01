<!-- source: sha256:c6927e65d5cf -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">マウスポインターの位置で開く Windows 用の円形メニュー。アプリを開いたり、コマンドを実行したり、選択したテキストを操作したり、ファイルを変換したりできます。</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="最新リリース"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="総ダウンロード数"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="ライセンス"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20and%2011-informational" alt="対応環境: Windows 10 / 11">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="ウェブサイト"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">AI の助けを借りて翻訳されています。最新版は<a href="../../README.md">英語の README</a>です。</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="Whirl のホイール: アプリ、フォルダー、コマンドなどを配置でき、1～10 個の項目が円全体を埋めます。"></p>

## Whirl を使う理由

よく使うものが、ポインターがどこにあっても、キー 1 回と少しのマウス移動だけで手に入ります�**Alt+Q** を押したまま、ポインターを合わせて離します。ドラッグ中のファイルも、そのまま自分の PC 上の同じホイールで別の形式に変換できます。

## 主な機能

- アプリ、ファイル、フォルダー、ウェブサイトを開き、コマンドを実行し、ショートカットキーを押します。
- サブメニュー: 1 つの項目にさらに最大 10 個、その各項目には 3 階層目に最大 5 個まで入れられます。
- 選択中のテキスト専用のホイールや、選んだアプリごとに別のホイールを用意できます。
- 内蔵の変換機能: ファイルを形式の上にドラッグするだけです。
- 自分だけのアイコン。アプリにはアプリ自身のアイコン、ウェブサイトにはそのサイトのアイコンが表示されます。
- ホイールそのものがエディターになっている設定画面。

<details>
<summary><b>その他の機能</b></summary>

- マウスでもキーボードでも使えます。文字を入力して検索できます。
- 普段使いのホイールは最大 8 個（Page Up と Page Down で切り替え）、アプリ別のホイールは最大 32 個まで作成できます。VS Code 用のホイールが最初から入っています。
- 「再起動」のように取り消しにくい操作は、長押ししている間だけ実行されます。
- Windows のコントラスト テーマに対応しています。
- 最初のセットに加えて、さらに 143 個のアイコンから選べます。
- 自分のアイコンには、SVG ファイル、貼り付けた SVG コード、または画像を使えます。
- Rust 製。Windows の標準機能で直接描画するため、内部に Web エンジンはありません。

</details>

コミット `02d6440` 時点で GitHub の Windows マシンにて計測: インストーラー 8.3 MB（8,330,304 バイト）、インストール後 29.8 MB（29,846,424 バイト）、待機時のプライベートメモリ 5.2 MB、ホイールが開くまでの時間は 22.8 ms（中央値）、24.2 ms（95 % の場合）。お使いの PC 環境によって異なります。

## インストール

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

## クイックスタート

1. **Alt+Q** を押し続けます。ポインターの位置にホイールが開きます。
2. 目的の場所にポインターを合わせるか、矢印キーを押します。
3. キーを離すと選択されます。クリックや **Enter** でも選べます。サブメニューがある場所では 2 つ目のリングが開きます。
4. 中央でキーを離すか、**Escape** を押すとホイールが閉じます。
5. テキストを選択して、もう一度 **Alt+Q** を押し続けてみてください。そのテキスト用のホイールが開きます。

これは **Quick** モードです。設定の **How to pick** で選べる **Manual** モードでは、**Alt+Q** を一度押してからクリックします。

すべてのキー操作は[ユーザーガイド](../USER-GUIDE.md#keys)に載っています。

## ドラッグして変換

1. エクスプローラーで 1 つ以上のファイルをドラッグし始めます。マウスボタンは押したままにします。
2. **Alt+Q** を押します。そのファイルを変換できる形式がホイールに表示されます。
3. ホイールはすぐにファイルを受け取ります。マウスボタンを離して、形式を選びます。

新しいファイルは元のファイルと同じ場所に保存されます。元のファイルは変更されず、何も上書きされません。画像、PDF、動画、音声、字幕、文書、表計算、データ、アーカイブ、電子書籍、フォント、3D モデル、地図、連絡先、図面に対応しています。[対応形式の一覧](../USER-GUIDE.md#what-it-converts)と制限事項はユーザーガイドにあります。

## 画像をアップスケールする

PC 上で動く AI モデルで、画像の幅と高さを 2、4、8、16 倍にします。設定の **Add-ons**（アドオン）ページでモデルをダウンロードし、変換ホイールの **Tools**（ツール）ページで **Upscale**（アップスケール）を選びます。Vulkan 対応のグラフィックカードが必要で、結果は最大 268 メガピクセルです。

## リンクからダウンロードする

リンクをドラッグして **Alt+Q** を押すと、ホイールが受け取ります。動画は、リンクにある画質で MP4、WEBM、MKV として保存できます。音声だけを MP3、M4A、Opus として保存したり、字幕を保存したりもできます。これには yt-dlp を使います。設定の **Add-ons** ページでダウンロードします。ダウンロードする権利があるものだけをダウンロードしてください。多くのサイトは利用規約でダウンロードを禁止しています。

## 設定

トレイアイコンを右クリックして **Settings**（設定）を選びます。アプリ、ウェブサイト、サブメニューなどのタイルをホイール上の場所にドラッグして配置し、場所同士をドラッグして移動し、**Bin**（ごみ箱）にドロップして削除します。ファイル、プログラム、ウェブのリンクも直接ドロップできます。ショートカットキーの変更、**Start with Windows**（Windows と一緒に起動）のオン・オフ、変換後のファイルの保存方法の設定も可能です。変更は自動で保存され、**Undo**（元に戻す）でホイールへの変更を 1 つずつ取り消せます。

初回起動時には、標準アイコンや無地の丸になっているホイール上のアプリに、それぞれのアプリ本来のアイコンが自動的に設定されます。自分で選んだアイコンが置き換えられることはありません。

## ドキュメント

- [ユーザーガイド](../USER-GUIDE.md): できることの一覧。
- [アーキテクチャ](../ARCHITECTURE.md): Whirl の仕組み。
- [開発](../DEVELOPING.md): ビルド、テスト、リリース。
- [変更履歴](../../CHANGELOG.md): 各バージョンの内容。

## セキュリティとプライバシー

- アカウント不要、トラッキングなし。Whirl は自分自身を更新しません。ダウンロードツールには **Update**（更新）ボタンがあります。
- ファイルはあなたの PC 上で変換、アップスケールされます。アップロードされることはありません。
- Whirl が自動でインターネットに接続するのは 1 つの目的だけです。ホイールに登録したウェブサイトのアイコンを、そのウェブサイト自身から取得するときです。この機能はオフにできます。
- アドオンが取得されるのは、**Download**（ダウンロード）か **Update** を押したときだけです。リンクの情報は、ホイールが受け取った後にだけ問い合わせます。
- 選択したテキストで **Search**（検索）を選ぶと、ブラウザーでそのテキストの Google 検索が開きます。
- `config.json` には、選択したときに実行されるコマンドが含まれます。信頼できない人からもらったファイルは使わないでください。

詳細と問題の報告方法は [SECURITY.md](../../SECURITY.md) にあります。

## アンインストール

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

- アイコンはこのプロジェクトのアイコンライブラリのものです。一部は [Lucide](https://lucide.dev)（ISC）を描き直したもので、その一部は [Feather](https://github.com/feathericons/feather)（MIT）に由来します。
- 変換機能では、無改変の [FFmpeg](https://ffmpeg.org) を GNU Lesser General Public License バージョン 2.1 以降のもとで使用しています。ソースコードは [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz) にあり、各リリースにも `Whirl-<version>-media-sources.zip` としてソースコードが含まれています。
- FFmpeg には LAME、libopus、libvorbis、libogg、libvpx、libwebp、dav1d、zlib、および mingw-w64 ランタイムが含まれており、それぞれ独自のライセンスが適用されます。
- アドオンはインストーラーに含まれていません。設定からダウンロードします。内訳は yt-dlp（GPL-3.0-or-later）、QuickJS-NG（MIT）、Real-ESRGAN-ncnn-vulkan（MIT）、Real-ESRGAN のモデル（BSD-3-Clause）、Philip Hofmann の 4xHFA2k（CC BY 4.0、ncnn に変換）です。
- その他のライセンスは、Whirl と一緒にインストールされる `THIRD-PARTY-NOTICES.txt` に記載されています。トレイメニューの **Licences**（ライセンス）から開けます。
- Whirl は Kando と Arc から着想を得ています。これら 2 つおよび Microsoft とは一切提携しておらず、推奨も受けていません。Windows は Microsoft の商標です。
