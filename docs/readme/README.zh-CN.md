<!-- source: sha256:c6927e65d5cf -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">适用于 Windows 的圆形菜单，在鼠标指针处打开：启动应用、运行命令、处理选中文字和转换文件。</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="最新版本"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="总下载量"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="许可证"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20and%2011-informational" alt="平台：Windows 10 和 11">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="网站"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">在 AI 帮助下翻译。<a href="../../README.md">英文 README</a> 为最新版本。</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="Whirl 转盘：1 到 10 个项目填满整个圆，可放置应用、文件夹、命令等。"></p>

## 为什么选择 Whirl

无论鼠标指针在哪里，常用的东西只需按一下键、动一下手就能打开�按住 **Alt+Q**，指向目标后松开。正在拖拽的文件也能在同一个转盘上直接转换格式，全程在你自己的电脑上完成。

## 功能

- 打开应用、文件、文件夹和网站，运行命令，以及模拟快捷键。
- 子菜单：一个项目最多还能再放 10 个，其中每个又可在第三层放最多 5 个。
- 选中文字时显示专属转盘，也可以为指定的每个应用单独设置转盘。
- 内置转换器：把文件拖到对应格式上即可转换。
- 支持自定义图标。应用显示自己的图标，网站也显示网站的图标。
- 在设置窗口中，转盘本身就是编辑器。

<details>
<summary><b>更多功能细节</b></summary>

- 支持鼠标或键盘操作，直接打字即可搜索。
- 最多可设 8 个日常转盘（用 Page Up 和 Page Down 切换），以及最多 32 个单应用转盘。已内置 VS Code 转盘。
- 难以撤销的操作（例如重启 / Restart）只有在你按住不放时才会执行。
- 跟随 Windows 高对比度主题。
- 除了默认图标外，还有 143 个图标可供选择。
- 自定义图标可以来自 SVG 文件、粘贴的 SVG 代码或图片。
- 使用 Rust 编写，直接调用 Windows 自身绘图，不内置网页引擎。

</details>

在 GitHub 的 Windows 机器上于提交 `02d6440` 时测得：安装包 8.3 MB（8,330,304 字节），安装后 29.8 MB（29,846,424 字节），空闲时专用内存 5.2 MB，转盘打开耗时中位数为 22.8 ms，95 % 的打开操作在 24.2 ms 内完成。你的电脑上结果会有所不同。

## 安装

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

## 快速开始

1. 按住 **Alt+Q**，转盘会在鼠标指针处打开。
2. 将鼠标移到某个位置，或按方向键选择。
3. 松开按键即可选中。点击或按 **Enter** 也可以。带有子菜单的位置会打开第二圈。
4. 在中间松开按键，或按 **Escape** 关闭转盘。
5. 选中一段文字后再按住 **Alt+Q**，就会打开针对这段文字的转盘。

这是 **Quick** 模式。在设置的 **How to pick** 中可以选择 **Manual** 模式：按一次 **Alt+Q**，然后点击。

所有按键说明都在[用户指南](../USER-GUIDE.md#keys)中。

## 拖拽转换

1. 在文件资源管理器中开始拖拽一个或多个文件，保持鼠标按键不松开。
2. 按下 **Alt+Q**，转盘会显示这些文件可以转换成的格式。
3. 转盘会立即接收文件：松开鼠标按键，然后选择格式。

新文件会保存在原文件旁边，原文件不会被修改，也不会覆盖任何已有文件。支持图片、PDF、视频、音频、字幕、文档、电子表格、数据、压缩包、电子书、字体、3D 模型、地图、联系人和绘图。完整的[格式列表](../USER-GUIDE.md#what-it-converts)和相关限制见用户指南。

## 放大图片

用在你电脑上运行的 AI 模型，把图片的宽和高放大到 2、4、8 或 16 倍。在设置的 **Add-ons**（附加组件）页面下载模型，然后在转换转盘的 **Tools**（工具）页面选择 **Upscale**（放大）。需要支持 Vulkan 的显卡，结果最大为 268 百万像素。

## 从链接下载

拖动链接并按下 **Alt+Q**，转盘就会接收它。可以按链接提供的画质把视频保存为 MP4、WEBM 或 MKV，也可以只把声音保存为 MP3、M4A 或 Opus，或保存字幕。这项功能使用 yt-dlp，你可以在设置的 **Add-ons** 页面下载它。请只下载你有权下载的内容；许多网站在服务条款中禁止下载。

## 设置

右键点击托盘图标并选择 **Settings**（设置）。你可以将应用（App）、网站（Website）或子菜单（Submenu）等磁贴拖到转盘的某个位置上，拖动各个位置来调整顺序，或者拖到 **Bin**（回收站）将其删除。文件、程序和网页链接也可以直接拖到转盘位置上。你还可以更改快捷键、开启 **Start with Windows**（开机自启），以及设置转换后文件的保存方式。更改会自动保存，**Undo**（撤销）可以一次一步撤销对转盘的修改。

Whirl 首次运行时，转盘上使用标准图标或纯色圆圈的应用会自动获取各自的图标。你自己选择的图标永远不会被替换。

## 文档

- [用户指南](../USER-GUIDE.md)：所有功能说明。
- [架构](../ARCHITECTURE.md)：Whirl 的内部构建方式。
- [开发指南](../DEVELOPING.md)：构建、测试与发布。
- [更新日志](../../CHANGELOG.md)：各版本的变更内容。

## 安全与隐私

- 没有账号，没有追踪。Whirl 不会自行更新；下载工具有一个 **Update**（更新）按钮。
- 你的文件就在你的电脑上转换和放大，不会被上传。
- Whirl 只会因为一件事自动联网：向你添加到转盘的网站请求该网站的图标。你可以关闭此选项。
- 只有当你按下 **Download**（下载）或 **Update** 时，才会获取附加组件。只有转盘接收链接之后，才会查询该链接。
- 对选中文字执行 **Search**（搜索）会打开浏览器，在 Google 中搜索该文字。
- `config.json` 保存了选中后会执行的命令，请勿使用来自不可信来源的配置文件。

详细信息及问题报告方式见 [SECURITY.md](../../SECURITY.md)。

## 卸载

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

- 图标来自本项目的图标库。其中部分重绘自 [Lucide](https://lucide.dev)（ISC），其中又有部分源自 [Feather](https://github.com/feathericons/feather)（MIT）。
- 转换器使用未经修改的 [FFmpeg](https://ffmpeg.org)，遵循 GNU Lesser General Public License 第 2.1 版或更高版本。源码地址为 [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz)，每个发布版本都会在 `Whirl-<version>-media-sources.zip` 中附带源码。
- FFmpeg 包含 LAME、libopus、libvorbis、libogg、libvpx、libwebp、dav1d、zlib 和 mingw-w64 运行时，各自遵循其原有的许可证。
- 附加组件不包含在安装程序中，需要在设置中下载。它们是 yt-dlp（GPL-3.0-or-later）、QuickJS-NG（MIT）、Real-ESRGAN-ncnn-vulkan（MIT）、Real-ESRGAN 模型（BSD-3-Clause），以及 Philip Hofmann 的 4xHFA2k（CC BY 4.0，已转换为 ncnn）。
- 所有其他许可证都列在随 Whirl 一同安装的 `THIRD-PARTY-NOTICES.txt` 中。可通过托盘菜单中的 **Licences**（许可证）打开。
- Whirl 的灵感来自 Kando 和 Arc。它与这两者以及 Microsoft 均无隶属关系，也未获得其背书。Windows 是 Microsoft 的商标。
