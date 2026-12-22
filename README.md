<div align="center">
  <img src="android/app/src/main/res/mipmap-xxxhdpi/ic_launcher.png" width="108" alt="Lukon Lab">
  <h1>Lukon Lab</h1>
  <p><strong>从快门到出片，在 Android 手机上收片、选片、显影和调色。</strong></p>
  <p>An Android RAW editor for receiving, reviewing and developing camera originals.<br>Independent fork of <a href="https://github.com/Duecki1/CalibRaw">CalibRaw</a> · Android ARM64 · Windows preview · <a href="LICENSE">GPL-3.0-or-later</a></p>
  <p><strong><a href="https://github.com/LCM1999/Lukon-Lab/releases/download/android-0.1.0/Lukon-Lab-0.1.0-arm64-v8a.apk">下载 Android APK · 0.1.0 预览版</a></strong> · <a href="https://github.com/LCM1999/Lukon-Lab/releases">版本说明与校验值</a></p>
  <p><a href="#quick-start">快速开始</a> · <a href="#cameras">相机兼容性</a> · <a href="#build">从源码构建</a> · <a href="#license">许可与致谢</a></p>
</div>

<p align="center">
  <img src="docs/images/lukon/launch.png" width="30%" alt="Lukon Lab 启动页与 CalibRaw 致谢">
  <img src="docs/images/lukon/z50ii-color.png" width="30%" alt="尼康 Z50II 无损 NEF 的色温和饱和度调整">
  <img src="docs/images/lukon/s9-light.png" width="30%" alt="松下 S9 RW2 的曝光和高光调整">
</p>

<p align="center"><sub>Android 真机截图 · Nikon Z50II 与 Panasonic S9 照片来自 <a href="https://raw.pixls.us/">raw.pixls.us</a> 的 CC0 样片</sub></p>

**这是一个为尼康、松下双持用户定制化的CalibRaw版本，完全基于我个人的使用习惯打造。** 由于我非常喜欢Lumix Lab简单易行的移动式后期工作流，而Nikon又缺少符合我使用习惯的后期APP，因此我在大白龙（ChatGPT Astra）和大肥鱼（Deepseek Flash）的帮助下制作了 **Lukon Lab**。设计的主力工作平台是 Android，扩展了针对nikon z502的图传支持，以及一些LRC式的后期调色操作。Windows 版在CalibRaw的基础上进一步拓展了多帧合成功能。仓库提供源码，完整应用的安装标识为 `app.lukon.lab`。

## 拍摄工作流

- **收片**　用尼康相机热点传入新照片，或监看已授权的文件夹。收片台可筛选本次新增的文件。
- **选片**　先看 JPEG，选中后点「转选 RAW」。只有同一目录下存在唯一同名原片时才会切换。
- **显影与调色**　调整曝光、白平衡和颜色。拖动曲线时可同时观察直方图。可导入 3D `.cube`，也可使用内置的 8 款 Lightframes LUT。
- **合成与导出**　同曝光连拍可做[平均堆栈](docs/lukon-stack.md)。单张可按原尺寸导出 JPEG，Android 默认图片导出目录为 `Pictures/Lukon Lab`。

<a id="quick-start"></a>
## 快速开始

**安装**　从 [GitHub Releases](https://github.com/LCM1999/Lukon-Lab/releases) 下载 ARM64 APK，或[从源码构建](#build)。预览版采用独立发布签名，无法直接覆盖同包名的调试版。请先备份应用内的原片和编辑记录，卸载会清除应用私有数据。

**没有相机也可以试用。** 在图库中点「添加照片」导入一张无损压缩 NEF 或 RW2。打开原片，在「编辑 → 曲线」调整明暗，再选「导出 → JPEG → sRGB」。也可以通过「文件夹 → 系统图库」选择照片。

**用 Nikon Z50II 自动收片**

1. 在相机里将 RAW 录制设为「无损压缩」。进入「网络菜单 → 连接到 FTP 服务器」，创建直接连接。注意「连接至智能设备」是另一个入口。
2. 手机加入机身热点。在 Lukon Lab 图库点相机图标，进入「收片台 → 相机热点」，按页面显示的手机 IP 和端口配置相机。
3. 热点快捷模式使用普通 FTP、匿名登录、主文件夹和 PASV。开启自动上传，**关闭上传后删除**。保持应用在前台，试拍一张，再到「新到」查看。

普通 FTP 明文传输。请只在自己控制的相机热点或可信专用网络中使用，保留存储卡原片。详见[相机连接与排错](docs/lukon-camera.md)和[收片台操作](docs/lukon-inbox.md)。

<a id="cameras"></a>
## 相机兼容性

| 设备或场景 | 当前支持与验证范围 |
| --- | --- |
| Nikon Z50II · Wi-Fi | 独立收片测试包在真机上完成了热点直连、新拍自动上传和重复文件处理。完整应用通过了手机本地 FTP 回环收片，尚待用机身复测整条流程。 |
| Nikon Z50II · NEF | 公开无损压缩样片已在手机上完成显影、调色和 5600 × 3728 JPEG 导出。Windows x64 的本地 upstream 验证构建已实测 HE 与 HE★ 的完整传感器解码；默认禁用构建仍只接收这两种文件，不能显影。 |
| Panasonic LUMIX S 系 | 用厂商应用传片，在「文件夹 → LUMIX Lab」授权实际保存目录。尚未实现松下私有 Wi-Fi 直连。S9 的公开 RW2 样片已在手机上显影并导出 6016 × 4016 JPEG。 |
| USB · MTP | 已接入 Android USB Host 与 MTP。机身兼容性和连接期间能否拍摄仍需实测。 |

<a id="not-supported"></a>
**格式限制**　默认构建不编译 Nikon HE / HE★ 解码器，也没有 HEIC / HEIF 解码器；看到内嵌 JPEG 预览不代表 RAW 能显影。已在 Windows x64 本地验证 Z50II 的 HE（压缩值 13）和 HE★（14）完整解码：构建时设置 `LUKON_NIKON_HE=upstream`，详见[开发说明](docs/DEVELOPMENT.md)与[本机实测记录](docs/lukon.md#实测样片)。其他机型、平台和渠道仍按禁用构建验收。建议先用一张照片测试完整流程。

**GPU 与 AI**　编辑器使用 Vulkan。设置中的「将 GPU 用于 AI（实验性）」独立控制模型推理，可回退到 CPU。不同机型与模型的表现有差异，首次运行可能较慢。参见[实测数据与构建说明](docs/lukon.md)。

<a id="build"></a>
## 从源码构建

### Android ARM64

从仓库根目录运行。准备 Rust 1.95.0、JDK 17、Android SDK 36、Build Tools 35.0.0、NDK 28.2.13676358 和 CMake 3.22.1、4.1.2。先按 [Android 构建指南](docs/DEVELOPMENT.md#android-build--signing) 安装其余原生依赖，配置 Android SDK 路径。

```sh
rustup target add aarch64-linux-android
cargo install cargo-ndk --version 4.1.2 --locked
./gradlew :app:assembleDebug -PcalibrawRustFeatures=fdroid
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
```

首次 Gradle 构建会联网获取原生依赖，并从源码构建支持 WebGPU 的 ONNX Runtime。这里使用 `fdroid` 特性关闭指向 CalibRaw 的 GitHub 更新检查。调试包只适合开发测试。

Windows 上的[本机打包脚本](scripts/lukon-lab.ps1)依赖预先准备的 `work/` 工具链与原生库，全新检出请使用上面的 Gradle 流程。

### Windows x64

安装 Visual Studio C++ Build Tools、Windows SDK、Python 3、Rust 1.95.0 和 PowerShell 7，在仓库根目录运行。

```powershell
pwsh -NoProfile -File .\scripts\lukon-windows.ps1
.\target\nikon-he\disabled\debug\calibraw.exe

# Nikon HE/HE★ 本地验证构建（只用于已核验的渠道）
$env:LUKON_NIKON_HE = 'upstream'
pwsh -NoProfile -File .\scripts\lukon-windows.ps1
.\target\nikon-he\upstream\debug\calibraw.exe
```

Windows 版保留上游内部可执行文件名。脚本还会构建用于解码检查和平均堆栈的 `lukon.exe`，以及独立 FTP 接收器 `lukon-receive.exe`。`LUKON_NIKON_HE` 只接受 `disabled`（未指定时的默认值）和 `upstream`；两种模式分别使用自己的 LibRaw 编译目录与 Cargo 输出目录。详见[开发说明](docs/lukon.md#构建)。
Windows 界面默认以 Direct3D 12 + DirectComposition 呈现，以避免窗口化 G-SYNC / FreeSync 闪烁；构建脚本会把 Windows SDK 的 `dxcompiler.dll` 和 `dxil.dll` 放到可执行文件旁，运行和打包时请保留。

## 反馈问题

请说明相机型号与固件、手机型号与 Android 版本、RAW 压缩选项，以及问题发生在连接、传输、解码还是导出。附上最短复现步骤。请遮挡照片、Wi-Fi 密码、FTP 凭据和设备序列号。需要样片时，优先提供可公开使用的样片链接。

<a id="license"></a>
## 许可与致谢

Lukon Lab 基于 [CalibRaw 1.6.1 · 8262d46](https://github.com/Duecki1/CalibRaw/tree/8262d46bfcab61515032fa3d36232fa9d93a8fdb) 独立开发。感谢 Duecki 和所有上游贡献者。

> **Modification notice · 2026-12-22**
>
> Lukon Lab contributors modified CalibRaw to add camera transfer, an Android shooting inbox, JPEG-to-RAW selection, mean stacking, mobile editing tools and Lukon Lab branding.
>
> CalibRaw © 2026 Duecki and CalibRaw contributors. Lukon Lab is distributed under the GNU General Public License, version 3 or any later version, without warranty.

本项目采用 **[GPL-3.0-or-later](LICENSE)**。保留上游打包流程使用的 [COPYING](COPYING)。第三方代码、模型、配置数据和 LUT 各自的来源与许可见[第三方声明](THIRD_PARTY_NOTICES.md)。分发二进制时请一并提供对应版本源码、构建说明和适用的许可声明。

感谢 [LibRaw](https://github.com/LibRaw/LibRaw)、[Rawler](https://github.com/dnglab/dnglab)、[Lensfun](https://github.com/lensfun/lensfun)、[darktable](https://www.darktable.org/)、[GIMP](https://www.gimp.org/)、[Ansel](https://ansel.photos/)、[RapidRAW](https://github.com/CyberTimon/RapidRAW) 与 [halation-dctl](https://github.com/hotgluebanjo/halation-dctl) 对上游成像和编辑工具的贡献与启发。

收片流程参考了 [ZTransfer](https://github.com/RealCaCl2/ZTransfer) 的使用方式，未引入其源码或素材。Lukon Lab 是独立社区项目，与 Nikon、Panasonic 及其官方应用没有隶属关系。
