# Lukon Lab 开发版

目标是在 Android 上把相机收片、图库选片、RAW 调整和多帧合成串起来。Windows 版本先验算解码和成像。代码基于 [CalibRaw 1.6.1](https://github.com/Duecki1/CalibRaw/tree/8262d46bfcab61515032fa3d36232fa9d93a8fdb)，沿用 Rust、wgpu、egui、LibRaw、Rawler、上游侧车格式及 GPL-3.0-or-later。启动页和关于页保留上游致谢，另见 [上游署名与第三方声明](../THIRD_PARTY_NOTICES.md)。

## AI 降噪与羽毛细节

在「细节 → AI 降噪模型」或设置中选择 [Greycard](https://huggingface.co/jessolmstead/greycard-denoise)。两处共用一个偏好。已有选择和照片的已存结果会保留。更换模型后，点「重新应用」才会替换当前照片的结果。

| 模型 | 首次下载约 | 适用场景 |
| --- | ---: | --- |
| Fast | 9.2 MB | Android 初始选择，优先速度 |
| Balanced | 18.1 MB | 在耗时和纹理保留之间折中 |
| Best | 37.8 MB | Windows 初始选择，适合仔细比较纹理 |

每档包含 Bayer 和 X-Trans 两个模型。首次使用按需下载，校验后在本机运行。桌面版可能还需要单独下载 ONNX Runtime。Android 初始设置也会优先推荐能流畅运行的轻量辅助模型，仍可手动选择更高档。

拍鸟时，在 Z50II 或 S9 的 Bayer RAW 上试试 Best。放大到 100%，同时查看眼周羽毛和虚化背景。用「保留细节 60%」混回 40% 的原始传感器信号，有助于保留细纹，也会留下更多噪点。点「完整降噪 100%」对比，再用强度滑杆微调。切换强度无需重新推理。这里的百分比表示降噪结果的混合比例。X-Trans 只支持完整结果。JPEG 等已显影图片请用常规降噪。

### 公开样片上的强度对比

选用下文的 Z50II（#7762）和 S9（#7702）各一张。每张取中心与四个象限中心共五块，各模拟两档噪声。表内是每台相机十组测量的中位数。高频对比度越接近 1，越接近加噪前的局部变化。平坦区域误差越小，越接近加噪前的像素值。

| 模型与降噪强度 | Z50II 高频对比度 | Z50II 平坦区域误差 | S9 高频对比度 | S9 平坦区域误差 |
| --- | ---: | ---: | ---: | ---: |
| Fast 100% | 0.842 | 0.00179 | 0.879 | 0.00156 |
| Balanced 100% | 0.860 | 0.00176 | 0.884 | 0.00154 |
| Best 100% | 0.867 | 0.00175 | 0.891 | 0.00152 |
| Best 60% | 0.920 | 0.00277 | 0.934 | 0.00229 |

在相同的 100% 强度下，Best 的高频对比度在 20 组里有 18 组高于 Fast。原片自带的噪声也会计入高频对比度，结果只供选择起点。实拍时仍应查看原尺寸的羽毛纹理和背景颗粒。

<details>
<summary>测量方法与限制</summary>

取可见 Bayer 区域内的 672 × 672 像素块。以黑白电平归一化后的非负值 x 为参考，合成信号为 Poisson(x/a) × a 加独立零均值高斯噪声，负值截为零。实验选取的 (a, 高斯方差) 为 (0.001, 0.00001) 和 (0.0003, 0.000001)。中心坐标用原图宽高的四分之一为单位，NumPy default_rng 种子为 234 + 10 × 行坐标 + 列坐标。

按照 [Greycard 输入与逆变换](../crates/calibraw-ai/src/models/denoise/inference.rs) 使用上述已知噪声参数，在 ONNX Runtime 1.23.2 CPU 上直接运行 FP32 模型。每个位置只取其传感器对应颜色，按强度在线性域混合。仅统计中心 480 × 480 内参考值小于 0.7 的位置。每个位置的高频分量为该值减去上下左右各距两像素的四个同色值的均值。按参考高频幅度选取最高 10% 计算输出高频对参考高频的过原点回归斜率，最低 35% 计算输出相对参考的均方根误差。

这项对比没有经过整张照片的噪声估计、拼块、去马赛克和导出。也没有使用私人照片或改写项目的回归测试基准。

</details>

## 手机图标与 GPU

运行 `cargo xtask icons` 可重新生成桌面和 Android 图标。荣耀 AAP-AN00 的系统图标蒙版为正方形，本机打包脚本默认使用带透明圆角的 PNG。传入 `-AdaptiveIcon` 或使用 Gradle 构建可使用系统自适应图标。轻触冷启动致谢页即可跳过。

位图放在 `mipmap-xxxhdpi` 下，以 192 像素表示 48 dp。该手机在 560 dpi 下解码为 168 像素，桌面实际显示的有色区域约 170 像素。`anydpi` 只留给自适应 XML。对照测试中，旧 PNG 按资源密度 65534 缩放后仅剩 2×2 像素，透明边角和文字均消失。

编辑预览使用 Vulkan。设置中的「将 GPU 用于 AI（实验性）」单独控制 ONNX 模型推理，默认关闭。开启后只影响新模型会话。内存不足、驱动不兼容时可回退 CPU。若遇崩溃、错误蒙版或变慢，可在设置里关闭该开关。

荣耀 AAP-AN00（Adreno 840）使用与安装包一致的 ONNX Runtime 和独立测试程序，对公开样片解码后运行 [U²-Netp](https://github.com/danielgatis/rembg/blob/main/rembg/sessions/u2netp.py) 320×320 前景分割。每种后端各跑三次，单位为毫秒。

| 样片 | CPU | WebGPU | 归一化蒙版平均绝对误差 |
| --- | --- | --- | --- |
| Z50II 无损 NEF | 310 / 307 / 243 | 544 / 121 / 126 | 0.00000101 |
| S9 RW2 | 321 / 278 / 226 | 530 / 124 / 125 | 0.00000261 |

计时只含推理，首轮有预热开销。两张样片前景占比很小，这组结果仅验证后端执行及数值一致性。测试用约 4.6 MB 的模型未随包分发，应用内大型模型和完整出片耗时需另测。

## 试用

首次检出请先按[从源码构建](../README.md#build)生成并安装 Android 调试包。进入图库，点顶部的相机图标打开收片台。详见[手机连接、原片选择和出片](lukon-camera.md#lukon-lab-手机版)。本地脚本 `scripts/lukon-lab.ps1` 生成的 `work/phone/Lukon-Lab.apk` 和工具缓存不随仓库分发。

从相机或传输软件收片时，先打开 [收片台操作指南](lukon-inbox.md)。普通图库沿用上游的 RAW+JPEG 配对和折叠偏好，收片台临时展开两种文件，支持先看 JPEG 再转选原片。

### 文件夹、曲线和 LUT

- 在手机图库左上角打开「文件夹」。点「系统图库」可选择照片并导入副本。系统选择器可能不显示某些 RAW，仍可使用「添加照片 → 导入照片」打开文件选择器。应用无需申请整个相册的读取权限。
- 点「LUMIX Lab」，授权厂商应用实际保存照片的目录。选择器会尝试从 Pictures 开始，卷名和目录名由手机决定。授权后可从「关联文件夹」直接打开它。编辑记录会保存在所选目录，因此需要可写权限。为避免导入无关照片，建议只选择对应的相册子目录。
- 在「编辑 → 曲线」中，主曲线背景显示当前预览的 RGB 输出分布。选择单通道后背景跟随通道。拖动控制点时直方图异步更新。切换照片、裁剪或对比原图时，图表可能短暂留空。蒙版的局部曲线不显示全图分布。
- 在「编辑 → LUT → 在线 LUT」中选择 [Lightframes](https://www.lightframes.si/free-presets-luts) 的一个风格。下载后再点本地列表里的风格应用，调整强度。已入库的项目在菜单中标有勾号。下载仅请求所选的公开文件，超时、失败或内容版本不一致时使用随包的离线副本，不发送照片。
- 同一菜单中的 [LUMIX Color Lab](https://lumix-base.jpn.panasonic.com/color-lab/) 打开松下官方网站。按其要求登录、核对用途并下载，解压后从「导入」选择兼容的 3D `.cube`。请核对 LUT 所需的色彩空间和照片风格，专为 V-Log 或特定机内照片风格设计的 LUT 不保证与手机上的 sRGB 效果一致。

Windows 构建后运行 `target/nikon-he/<模式>/debug/calibraw.exe`（模式为 `disabled` 或 `upstream`，未指定 `LUKON_NIKON_HE` 时是 `disabled`）。Windows 版本沿用上游的部分设置路径。上游启动逻辑在 NVIDIA 设备上会尝试为本程序配置窗口 G-SYNC。界面默认通过 Direct3D 12 和 DirectComposition 的透明交换链呈现，让 DWM 始终参与合成，避免 AMD FreeSync / NVIDIA G-SYNC 把窗口化输入重绘当作游戏可变刷新率而造成闪烁；设置 `CALIBRAW_NO_COMPOSITOR_PRESENTATION=1` 或选择已保存的 Vulkan 后端可回到旧呈现路径。构建脚本会把 Windows SDK 的 `dxcompiler.dll` 与 `dxil.dll` 复制到可执行文件旁，它们是当前预览着色器所需的 DXC 运行时，运行时请保留在同目录。

1. 在图库打开照片所在目录，选择两张以上相同曝光、机型和尺寸的照片。
2. 在「更多」或右键菜单中选择「合并 → 平均堆栈」。手持连拍保留自动对齐，固定机位可以关闭。自动对齐因某些帧位移或缩放过大而失败时，会继续检查其余帧并在失败提示中列出全部超限帧；可移除这些帧后重试，或确认机位固定后关闭对齐。
3. 选择「合并并打开」继续调整。结果另存为带 `-Mean` 的 TIFF，源片和已有编辑记录保持不变。图库还保留上游的 HDR、景深合成与全景入口。

连拍从按路径排序的中间帧开始配准，计入每个位置的有效贡献，等权平均。未对齐区域不填黑。运动主体可能留下重影，包围曝光应使用 HDR 合并。此模式没有局部运动补偿。若提示纹理不足，仅在确认机位固定时关闭对齐。

命令行用法如下。写出目标必须为尚不存在的文件。

```powershell
.\target\nikon-he\disabled\debug\lukon.exe probe "D:\Photos\S9.RW2" "D:\Photos\Z50II.NEF"
.\target\nikon-he\disabled\debug\lukon.exe mean "D:\Photos\burst.tif" "D:\Photos\001.NEF" "D:\Photos\002.NEF"
.\target\nikon-he\disabled\debug\lukon.exe mean --tripod "D:\Photos\still.tif" "D:\Photos\01.png" "D:\Photos\02.png"
```

`probe` 读取完整传感器马赛克，检查尺寸、样本数和动态范围。它拒绝已去马赛克的栅格图和线性 DNG。批次逐张报告，任一失败返回非零。它不做色准认证。RAW 主文件写为线性 Rec.2020 RGB 浮点 TIFF，已显影图像写为 16 位 TIFF。

## 实测样片

来自 [raw.pixls.us](https://raw.pixls.us/) 的 CC0 3:2 样片，按 SHA-256 校验，保留在本地被忽略的 `work/samples`。未提供给协作模型。

| 相机和模式 | 样片编号 | Windows 实测 |
| --- | --- | --- |
| Panasonic DC-S9，常规 24 MP RW2 | 7702 | 6016 × 4016，24,160,256 个 Bayer 样本，124–4095 |
| Nikon Z50II，DX 无损压缩 NEF | 7762 | 5600 × 3728，20,876,800 个 Bayer 样本，1016–16383 |
| Nikon Z50II，DX 高效率★ NEF（压缩值 14） | 7763 | `upstream` 构建：5600 × 3728，20,876,800 个 Bayer 样本，1018–16383 |
| Nikon Z50II，DX 高效率 NEF（压缩值 13） | 7764 | `upstream` 构建：5600 × 3728，20,876,800 个 Bayer 样本，1016–16383 |

默认构建建议尼康使用无损压缩：`disabled` 模式以占位函数排除 HE 解码，详见 [开发说明](DEVELOPMENT.md)。本地 Windows x64 验证构建以 `LUKON_NIKON_HE=upstream` 选择同一归档的原版 `nikonhe.cpp`，HE 和 HE★ 三张样片的 `lukon probe` 均成功并返回完整 Bayer（退出码 0）；禁用组仅无损样片成功（退出码 1）。像素对照与模式切换记录另见本地 `work/nikon-he-verification.md`。两份相同的无损 NEF 副本已跑通对齐和 5600 × 3728 浮点 TIFF 写出。S9 的同图双份输入已跑通固定机位模式，输出 6016 × 4016 浮点 TIFF。两份输出的全部像素均为有限值。这个检查只能验证处理流程，真实手持连拍的位移、重影和降噪收益需另测。

## Windows 验证记录

从 `work/windows` 运行的命令行程序与图库使用同一个合成入口。以三组输入检查新功能。

- 两帧和三帧不同内容的图像与独立的加权平均对照相比，最大差异分别为 0.5 和 0.667 个 16 位量化单位。重复路径、不同尺寸、已有输出和无法配准的低纹理输入都被拒绝。
- 合成四张 1060 × 780 的测试图，加入独立噪声和最多 7 像素的水平或垂直位移。单帧、无噪声参考和合成图都通过相同的线性 Rec.2020 输出流程。以下数值按 0 到 1 归一化，误差统计排除四边各 15 像素。关闭对齐一行专门用来展示机位移动的影响。
- 以同一上游提交单独编译渲染程序，只适配 MSVC 的 LibRaw 构建。两套程序在本机产生的 212 个既有渲染结果逐字节相同。该项检查覆盖上游功能，新增堆栈由前两项单独验证。

| 合成图测试 | 平坦区域标准差 | 相对无噪声参考的均方根误差 |
| --- | --- | --- |
| 单帧 | 0.018536 | 0.020557 |
| 四帧自动对齐 | 0.009296 | 0.010296 |
| 四帧关闭对齐 | 0.009325 | 0.070286 |

工作区首轮测试的两项失败已分别复测通过。其一是 Windows 的 XMP 路径分隔符，其二是本地缺少渲染对照图。30 项 GPU 测试通过。界面检查修正了滚动后误点同名按钮的问题，随后完成全部 900 个界面场景的自动截图及断言。使用隔离的测试配置，未手工启动常规桌面窗口。格式、Clippy、依赖许可、架构、迁移和 JNI 契约检查通过。日志保存在本地 `work` 目录。

## 构建

首个 Android 预览版使用 Git 标签 `android-0.1.0`，APK 版本为 `0.1.0`（1000717）。Rust 工作区保留上游内核版本 1.6.1。常规构建请使用[首页的 Gradle 路径](../README.md#build)。

### Windows 本地 ARM64 发行包

此路径用于复现本项目的本地打包流程，使用通用 ARM64 Android 目标。先按下节的 Windows 脚本准备固定版本的 LibRaw 源码和 libclang。将 JDK 17 放在 `work/tools/java-check/jdk-17.0.21.1+2`，Android SDK 放在 `work/tools/android-sdk`，将 Rust 工具链和 Cargo 缓存分别置于 `work/tools/rustup` 与 `work/tools/cargo`。用 rustup 安装 `aarch64-linux-android` 目标。

1. 在仓库根目录运行 `bash scripts/generate_licenses.sh`。编译时应用会嵌入生成的 Rust 许可清单。
2. 配置自己签名用的 `CALIBRAW_ANDROID_KEYSTORE_PATH`、`CALIBRAW_ANDROID_STORE_PASSWORD`、`CALIBRAW_ANDROID_KEY_ALIAS` 和 `CALIBRAW_ANDROID_KEY_PASSWORD` 环境变量。不要提交密钥及口令。
3. 执行 `pwsh -NoProfile -File .\scripts\lukon-lab.ps1 -Release`。脚本以 release 配置和 fdroid 特性编译，校验并使用上游同版本的 ONNX Runtime，关闭 Android 调试开关，生成 `work/phone/Lukon-Lab-0.1.0-arm64-v8a.apk`。该路径不包含 Lensfun 数据库和 AI 模型权重。
4. 使用 Android Build Tools 中的 `apksigner verify --verbose --print-certs` 核对 APK。只有签名匹配时才能覆盖原安装。备份原片与编辑记录后再考虑更换签名。

### Windows 桌面验证版

Windows x64 需要 Visual Studio C++ Build Tools、Windows SDK、Python 3 和 Rust 1.95.0。项目已缓存 Rust 时脚本优先使用 `work/tools`。从项目根目录运行下列命令。推荐在独立 PowerShell 进程运行以隔离工具链环境。

```powershell
pwsh -NoProfile -File .\scripts\lukon-windows.ps1
pwsh -NoProfile -File .\scripts\lukon-windows.ps1 -Offline

# 仅用于已核验的本地渠道：启用 LibRaw 原版 Nikon HE/HE★ 解码
$env:LUKON_NIKON_HE = 'upstream'
pwsh -NoProfile -File .\scripts\lukon-windows.ps1 -Offline
```

首次构建用第一行，缓存齐备后可用第二行。脚本读取上游锁定的 LibRaw 版本与摘要（含原始与禁用实现的 SHA-256），以校验过的干净解压目录为源，分别建立 `work/tools/libraw-build/disabled` 与 `work/tools/libraw-build/upstream` 两个原生构建目录，以及 `target/nikon-he/<模式>` 两个 Cargo 输出目录。`disabled`（未指定时的默认值）编译项目 HE 占位实现；`upstream` 校验并编译归档原版 `nikonhe.cpp`。未知的 `LUKON_NIKON_HE` 立即报错。成功后 `calibraw-nikon-he-build.txt` 记录模式、解码器源摘要与静态库摘要，`calibraw-windows-build.txt` 记录目标、工具链和最终程序摘要；失败不会留下可被命中的新记录。当前 MSVC 开发版没有捆绑 Lensfun 或可选 AI 运行库，不用作发布包。上游 Linux/GNU 发布流程见 [开发说明](DEVELOPMENT.md)。

Android 使用独立安装标识 `app.lukon.lab`，保持 Java 命名空间与 JNI 签名。安装后使用独立的应用数据目录，旧图库不会自动迁移。需要 JDK 17、SDK 36、Build Tools 35.0.0、NDK 28.2.13676358、CMake 3.22.1 / 4.1.2 和 cargo-ndk 4.1.2。参考 [Android 构建指南](DEVELOPMENT.md#android-build--signing)。JNI 静态检查不能替代生成和安装 APK。

## 下一步

1. Android ARM64 真机测同一批样片、触控菜单和 2/4/8 帧的峰值内存。记录设备、失败帧与耗时。首版不承诺帧率。
2. 实测 [Z50II USB 与 Wi-Fi 接收](lukon-camera.md) 在实机上的连拍、断线、重传、冲突及相机电量影响。验证第三方软件向关联目录交付照片的全过程。
3. 继续做连拍折叠、照片取点、曲线和直方图联动。另行实现曝光融合、中位数、极值和局部运动补偿模式。
