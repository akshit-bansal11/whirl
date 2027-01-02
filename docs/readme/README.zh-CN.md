<!-- source: sha256:c39565116053 -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">适用于 Windows、macOS 和 Linux 的环形菜单，在鼠标指针处打开：打开应用、运行命令、处理选中的文本、转换文件。</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="最新版本"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="总下载量"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="许可证"></a>
<img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational" alt="平台：Windows、macOS、Linux">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="网站"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">在 AI 帮助下翻译。<a href="../../README.md">英文 README</a> 为最新版本。</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="Whirl 转盘：1 到 10 个项目填满整个圆，可放置应用、文件夹、命令等。"></p>

## 为什么用 Whirl

无论指针在哪里，常用的东西只需一个按键和一个动作。按住 **Alt+Q**（Mac 上为 **Option+Q**），指向目标，然后松开。正在拖动的文件可以在同一个轮盘上，在你自己的电脑里转换成其他格式。

## 功能

- 打开应用、文件、文件夹和网站，运行命令，发送快捷键。
- 一个轮盘可放 1 到 10 个项目，占满整个圆。每个项目最多可展开 10 个，其中每个又可在第三级放最多 5 个。
- 数字 1 到 9 和 0 选择这十个位置。
- 内置转换器：把文件拖到某个格式上。
- 为选中文本提供单独的轮盘，也可为你指定的每个应用配一个。
- 三种线条粗细的图标、自定义图标和网站的图标；在 Windows 和 macOS 上还有应用的图标。
- 设置窗口中轮盘本身就是编辑器，并有 **Look**（外观）分组来设置字体、大小和图标粗细。

<details>
<summary><b>更多功能说明</b></summary>

- 支持鼠标和键盘。直接输入即可搜索。
- 最多 8 个日常轮盘，用 Page Up 和 Page Down 切换；最多 32 个单应用轮盘。Windows 版附带一个 VS Code 轮盘。
- 难以撤销的操作（如 Restart 重启）只有在按住时才会执行。
- 自定义图标可来自 SVG 文件、粘贴的 SVG 代码或图片。
- 用 Rust 编写。轮盘由它自己绘制，内部没有网页引擎。

</details>

<p align="center"><img src="../../assets/editor.png" width="720" alt="Windows 上的设置窗口：轮盘本身就是编辑器。"></p>

<p align="center"><img src="../../assets/look.png" width="390" alt="Windows 上的 Look 分组：带字体、字号、轮盘大小、图标大小和粗细的轮盘预览。"> <img src="../../assets/converter.png" width="390" alt="JPG 图片的转换轮盘及可转换的格式。"></p>

在 GitHub 的 Windows 机器上对 commit `4739d12` 测得：安装程序 8.5 MB（8,468,848 字节），安装后 30.3 MB（30,301,409 字节），空闲时私有内存 5.1 MB，轮盘打开用时 17.6 ms（11 次的中位数；启动后的第一次为 85.5 ms）。你的电脑上结果会不同。macOS 和 Linux 没有此类数据。

## 安装

macOS 版和 Linux 版只经过自动测试检查，没有人在真实机器上检查过。三个系统的设置窗口相同，轮盘本身就是编辑器。

### Windows

Whirl 需要 64 位 Windows 10(1607 版或更高版本)或 Windows 11。

1. 前往[发布页面](https://github.com/akshit-bansal11/whirl/releases/latest)下载 `Whirl-<version>-x64-setup.exe`。
2. 运行安装包。安装包没有经过代码签名，因此 Windows 可能会显示 **Windows 已保护你的电脑**。这意味着 Windows 无法识别发布者。如果你信任该文件，请选择 **更多信息**，然后选择 **仍要运行**。

它只为当前用户安装，不需要管理员权限。安装后，Whirl 会驻留在系统托盘（时钟旁边）。左键点击图标可打开转盘，右键点击可打开菜单。如果旧版 Whirl 正在运行，请先从该菜单退出，再进行安装。

如果想先验证文件，可以将它的指纹与同一发布页面 `SHA256SUMS` 文件中的对应行进行比对：

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

使用 [GitHub CLI](https://cli.github.com)，你还可以验证该文件是否由本仓库构建：

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

### macOS

需要 macOS 11 或更高版本，支持 Apple 芯片和 Intel。从[发布页面](https://github.com/akshit-bansal11/whirl/releases/latest)下载 `Whirl-<version>-macos-universal.dmg`，把 **Whirl** 拖到**应用程序**。

Whirl 未经 Apple 公证，因此 macOS 不会直接打开它。如果你信任该文件：

1. 尝试打开 Whirl，然后关闭警告。不要把 Whirl 移到废纸篓。
2. 打开**系统设置**，再打开**隐私与安全性**。
3. 向下滚动，点按**仍要打开**，然后点按**打开**。

详见[在 macOS 上安装 Whirl](../INSTALL-MACOS.md)。

### Linux

提供 x64 和 arm64 的 `.deb`、`.rpm` 和 `.tar.gz`。Whirl 可在 X11 上运行，也可在 KDE Plasma、GNOME 或 sway 的 Wayland 上运行，后者有些操作还不能用。见[在 Linux 上安装 Whirl](../INSTALL-LINUX.md)。

## 快速开始

1. 按住 **Alt+Q**，转盘会在鼠标指针处打开。
2. 指向某个项目、用方向键，或按它的编号（1 到 9，第十个按 0）。
3. 松开即选中。单击或按 **Enter** 也可以。带子菜单的项目会打开第二圈。
4. 在中间松开按键，或按 **Escape** 关闭转盘。
5. 选中一段文字后再按住 **Alt+Q**，就会打开针对这段文字的转盘。

这是 **Quick** 模式。在设置的 **How to pick** 中可以选择 **Manual** 模式：按一次 **Alt+Q**，然后点击。

所有按键说明都在[用户指南](../USER-GUIDE.md#keys)中。

## 拖拽转换

1. 在文件管理器中开始拖动一个或多个文件。保持按住鼠标键。
2. 按下 **Alt+Q**，转盘会显示这些文件可以转换成的格式。
3. 松开鼠标键并选择格式。在 Mac 上以及使用 Wayland 的 Linux 上，请先稍微移动指针，让轮盘看到这些文件。

新文件会保存在原文件旁边，原文件不会被修改，也不会覆盖任何已有文件。支持图片、PDF、视频、音频、字幕、文档、电子表格、数据、压缩包、电子书、字体、3D 模型、地图、联系人和绘图。完整的[格式列表](../USER-GUIDE.md#what-it-converts)和相关限制见用户指南。

## 放大图片

适用于 Windows、macOS 和 x64 Linux。用在你电脑上运行的 AI 模型把图片的宽和高放大 2、4、8 或 16 倍。在设置的 **Add-ons**（附加组件）页面下载模型，然后在转换轮盘的 **Edit**（编辑）页选择 **Upscale**（放大）。需要支持 Vulkan 的显卡，结果最多 268 百万像素。

## 从链接下载

拖动链接并按 **Alt+Q**，轮盘会接收它。可按链接提供的画质将视频保存为 MP4、WEBM 或 MKV，或只保存声音为 MP3、M4A 或 Opus，或保存字幕。这需要 yt-dlp，在设置的 **Add-ons** 页面下载。只下载你有权下载的内容；许多网站在条款中禁止下载。

## 设置

打开托盘图标（Mac 上为菜单栏图标）的菜单并选择 **Settings**（设置）。把 App、Website、Submenu（子菜单）等磁贴拖到轮盘上，或按 **Add item**（添加项目）；拖动项目可移动，拖到 **Bin**（回收站）上可移除。文件、程序和网页链接也可以拖到轮盘上。在 **General** 页的 **Look** 中设置字体、字号、轮盘大小、图标大小和粗细。还可以更改快捷键、开启 **Start with Windows**（开机启动；在 macOS 和 Linux 上为 **Start at login**），并设置转换后文件的保存方式。更改会自动保存，**Undo**（撤销）可逐步撤销对轮盘的修改。

在 Windows 上首次运行时，轮盘中使用标准图标或纯圆圈的应用项目会换成应用自己的图标。你选过的图标永远不会被替换。

## 文档

- [用户指南](../USER-GUIDE.md)：所有功能说明。
- [架构](../ARCHITECTURE.md)：Whirl 的内部构建方式。
- [开发指南](../DEVELOPING.md)：构建、测试与发布。
- [更新日志](../../CHANGELOG.md)：各版本的变更内容。

## 安全与隐私

- 没有账号，没有追踪。Whirl 不会自行更新；下载工具有一个 **Update**（更新）按钮。
- 文件在你自己的电脑上转换，不会上传。
- Whirl 只会为一件事自行联网：从你放到轮盘上的网站获取该网站的图标。可在设置中关闭。
- 只有当你按下 **Download**（下载）或 **Update** 时，才会获取附加组件。只有转盘接收链接之后，才会查询该链接。
- 对选中文字执行 **Search**（搜索）会打开浏览器，在 Google 中搜索该文字。
- `config.json` 保存了选中后会执行的命令，请勿使用来自不可信来源的配置文件。

详细信息及问题报告方式见 [SECURITY.md](../../SECURITY.md)。

## 卸载

macOS 和 Linux 请见上面的安装页面。Windows 上：

1. 右键点击托盘图标并选择 **Quit**（退出）。
2. 打开 Windows **设置**，然后进入 **应用**，再进入 **安装的应用**。
3. 找到 **Whirl**，然后选择 **卸载**。

你的设置会保留。如果想一并移除，请删除 `%APPDATA%\Whirl` 文件夹。

## 参与贡献

- 发现 bug 或有功能建议：[提交 issue](https://github.com/akshit-bansal11/whirl/issues/new/choose)。
- 安全问题：请按照 [SECURITY.md](../../SECURITY.md) 的说明私下报告。
- 代码贡献：请阅读 [CONTRIBUTING.md](../../CONTRIBUTING.md)。所有人都需遵守[行为准则](../../CODE_OF_CONDUCT.md)。

## 支持

Whirl 是免费的。如果它对你有帮助，并且你想用金钱表达支持，有三种方式：

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**，全球可用。
- **[PayPal](https://paypal.me/AkshitBansal141)**，全球可用。
- **UPI**，可在印度的任意 UPI 应用中使用：`artistbansal2004@okaxis`

点个 Star、提交 bug 报告或向别人推荐 Whirl，同样非常有帮助。

## 许可证

[MIT](../../LICENSE)。

## 致谢

- 图标来自项目自己的图标库，采用 MIT 许可证。
- 网站文字使用 [Geist 和 Geist Mono](https://github.com/vercel/geist-font) 字体，依据 SIL Open Font License 1.1 授权（[全文](../../site/fonts/LICENSE-Geist.txt)）。
- 转换器使用未经修改的 [FFmpeg](https://ffmpeg.org)，遵循 GNU Lesser General Public License 第 2.1 版或更高版本。源码地址为 [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz)，每个发布版本都会在 `Whirl-<version>-media-sources.zip` 中附带源码。
- FFmpeg 附带其他库，各自遵循其许可证。
- 附加组件不包含在安装程序中，需要在设置中下载。它们是 yt-dlp（GPL-3.0-or-later）、QuickJS-NG（MIT）、Real-ESRGAN-ncnn-vulkan（MIT）、Real-ESRGAN 模型（BSD-3-Clause），以及 Philip Hofmann 的 4xHFA2k（CC BY 4.0，已转换为 ncnn）。
- 在 Linux 上，H.264 视频由 Cisco 的 OpenH264 库生成，它是需在 **Add-ons** 页面下载的附加组件。OpenH264 Video Codec provided by Cisco Systems, Inc. 采用 BSD 许可证，个人及无偿使用适用 Cisco 的 H.264 专利许可。
- 所有其他许可证都列在随 Whirl 一同安装的 `THIRD-PARTY-NOTICES.txt` 中。可通过托盘菜单中的 **Licences**（许可证）打开。
- Whirl 的灵感来自 Kando 和 Arc。它与它们、Microsoft 或 Apple 均无关联，也未获其认可。Windows 是 Microsoft 的商标，macOS 是 Apple 的商标，Linux 是 Linus Torvalds 的商标。
