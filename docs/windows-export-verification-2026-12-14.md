# Windows 导出修复验证记录 · 2026-12-14

## 结论与验证范围

Markdown Exporter 0.2.3 已在 Windows 上完成官方 OpenIDEA v0.1.59 / API 1.22 运行时的实际 WASI 组件导出验证。PDF、PNG 长图、PNG 分页、Word DOCX 均在包含中文和空格的独立测试项目中生成，并完成产物读取与结构验证。

本记录验证的是最终组件及隔离宿主链路。**真实已安装 IDE 中的新权限批准、菜单点击和升级后的窗口行为，仍需单独验收。** 本轮未修改用户的插件授权记录、项目信任记录或真实 Markdown 文件。

## 真实故障

用户原有 Windows 安装为 0.2.1。PDF 和 Word 的宿主错误明确指出：授权时没有在 PATH 上找到 `python3`；重启不会重新批准后来安装的程序。

0.2.2 的二进制输出同样统一调用 `project.run_process("python3", ...)`。该依赖仅用于把已经生成的字节写入磁盘。PDF 渲染、PNG 压缩与分页、DOCX 生成均在 Rust/Wasm 内完成；HTML 使用项目文本写入接口。

在独立 fixture 中，用原样固定 Python writer 调用当前 PATH 的 Windows Python 执行别名，复现退出码 **9009** 和 “Python was not found”，目标文件未生成。这个本机复现与用户宿主的“批准时缺少可执行程序”错误属于同一依赖链的两个检查点。

公开 SDK 没有 `Project::write_bytes`。通用 `fs::write_bytes` 使用另一套固定根授权，不适合用来替代项目写入边界。SDK 的 `to_ipc` 已把 Windows 驱动器和 UNC 路径转成统一斜杠格式；此次未更改生产路径解析逻辑。

## 修复与权限迁移

- Windows 根据宿主项目根的驱动器或 UNC 形式，选择系统 `powershell.exe`。WASI 的编译目标不用于判断宿主操作系统。
- macOS/Linux 保留原有 Python 3 writer。Windows 不回退到旧的 Python 授权绑定，也不依赖某个用户目录中的 Python。
- `project.read`、`editor.read`、`project.write` 保持必需；平台进程权限分别声明为可选的 `process:powershell.exe` 和 `process:python3`。
- Windows 升级后，需要通过 IDE 的正式“设置 › 插件”流程授予 `process:powershell.exe` 并批准系统程序。旧 Python 权限不能替代该批准。缺少新权限时，错误提示说明需要 PowerShell，并明确无需安装 Python。
- 插件在激活时记录项目写入能力，并在导出入口检查；进程调用继续经过宿主的项目信任与批准程序检查。HTML 无需进程权限。
- 输出继续使用源 Markdown 的目录和文件名。已有文件仍使用原来的覆盖确认。

固定 PowerShell 脚本以 `-NoLogo -NoProfile -NonInteractive -Command` 调用。脚本本体为 **3,069 个 UTF-8 字节**，满足 SDK 单参数 4,096 字节上限。路径和文件内容不拼进脚本：标准输入仅包含两个 ASCII Base64 字段，分别承载 UTF-8 目标路径和已渲染字节。

写入器使用字面路径，检查当前项目范围、父目录和目标的重解析点，拒绝符号链接、目录联接和目录目标。它在同目录创建独占临时文件，刷新内容后通过 Replace 或 Move 原子落盘，失败时清理本次临时文件，并返回实际字节数供插件核对。

## 本机回归

### Rust 单元测试

未修改的 18fe6cc 基线在原生 Windows 上为 47 通过、11 失败。失败来自既有 POSIX 虚拟根、Windows 路径分隔符与 MockHost 精确字符串存储的差异。

本次只调整测试 fixture：原生 Windows 的虚拟项目使用驱动器根，同一图片注册等价的原生路径形式，路径目标仍严格匹配。生产路径与图片解析没有为测试放宽。最终结果：

**63 通过，0 失败，0 忽略。**

覆盖 Windows 四种二进制导出、旧 Python 授权升级状态、新 PowerShell 权限缺失、项目写权限缺失、覆盖拒绝、HTML、图片和渲染相关既有测试。

### 系统 PowerShell writer

生产脚本直接在系统 PowerShell 上验证 **9 项预期行为**，包括成功和拒绝分支：

| 检查 | 结果 |
|---|---|
| 中文、空格及命令符号作为文件名字面数据 | 字节逐一回读一致 |
| 覆盖已有普通文件 | 原子替换成功 |
| 嵌套中文目录 | 写入成功 |
| 项目外目标及同名前缀邻目录 | 拒绝，原内容保留 |
| 相对目标路径 | 拒绝 |
| 目录作为文件目标 | 拒绝 |
| 无效 Base64 数据 | 拒绝，不生成文件 |
| 通过目录联接写入 | 拒绝 |
| 覆盖目录联接本身 | 拒绝 |

普通文件符号链接的创建受到本机 Windows 1314 权限限制，该项明确记为未执行；目录联接的两个重解析点场景已实际执行。

## 最终组件与实际 WASI 运行

验证使用最终 0.2.3 官方构建的组件快照：

- 大小：**14,781,329 字节**
- SHA-256：`147b328397535095bd23f0675a0801dd09ab901f83dda83011cb751b39e19cc3`
- 官方 SDK 固定提交：`d63a0b9f5c0ceb86777fb662656c304871606fb2`
- 组件 API：**1.22.0**

隔离运行时只授予项目读写、编辑器读取和 Windows 的 PowerShell 进程能力。它精确核对固定脚本、参数、标准输入目标和当前目录后，调用系统 PowerShell；未授予 Python 进程能力。

保留官方默认限制：256 MiB 线性内存、每次普通调用 50 亿 fuel、普通调用 5 秒、后台任务 60 秒，后台 fuel 倍率 12。没有提高资源上限。

| 实际导出 | 结果 | 导出调用耗时 |
|---|---|---:|
| PDF | 3 页，4 个标题书签 | 1,242 ms |
| PNG 长图，72 DPI | 596 × 2,050 | 798 ms |
| PNG 长图，300 DPI | 2,481 × 8,541 | 1,865 ms |
| PNG 分页，150 DPI | 3 张，每张 1,241 × 1,754 | 2,571 ms |
| Word DOCX | 可解析的 OOXML 文档 | 723 ms |

上述耗时不含开发 harness 编译和组件 JIT 编译。相同实际运行时还验证了已有 DOCX 的覆盖拒绝和覆盖同意：拒绝时哨兵内容保留，同意后恢复有效文档，实际确认次数为 **2**。

## 产物读取验证

### PDF

原生 lopdf 读取了 41 个 PDF 对象、3 页页面内容、183 个文字绘制操作和 4 个书签。它的文本提取在该字体映射 fixture 上未通过尾标与中文断言，因此最终文字验收使用独立的 **pypdf 7.3.1**，对同一个实际产物做严格解析。

pypdf 确认：

- 3 页；
- “实际 WASM 验收”“表格”“扩展表格”“末尾标题”4 个书签，目录层级为 2；
- 原文 `TOKEN-END-55` 和“中文内容 54”可直接提取；
- 55 行中文表格内容全部存在；
- 粗体、斜体、删除线、已完成、待办等文字保留。

PDF SHA-256：

`0ded4084cb3989c8530039cd5c0d8eddcce52eacdf2af59ef46afed544047107`

没有通过重新生成 PDF 或修改插件来取得文字验证结果。**pypdf 是开发测试依赖，Windows 插件运行不需要 Python 或 pypdf。**

### PNG

两个长图及全部三张分页图均由原生 PNG 解码器完整解码，检查 RGB 像素、非空白内容和 DPI 元数据。独立 Python 检查逐块 CRC、文件边界及 IEND。实际 DPI 分别为约 72.009、299.9994、150.0124，符合像素每米换算的取整精度。

### Word

ZIP CRC 与全部 XML / relationships 解析通过。文档包含自动目录字段、60 个表格行、3 个重复表头标记、1 个跨列标记、超链接、PNG 与 SVG 图片，并保留中文内容和末尾标记。

未将这些结构验证表述为 Microsoft Word GUI 中的视觉排版验收。

## 最终验收脚本与证据

运行中旧临时 verifier 的初步结果未用作最终文字结论。导出完成后，工作树最新 verifier 对同一组产物重新验证，退出码为 **0**，最终状态为 **PASS**。

最终 verifier SHA-256：

`85495102ee890f95942fb390be7ffc9b5bedb260148c9a30149bf5e635d376fe`

证据均位于仓库忽略的验证目录，相对路径如下：

- `target/windows-export-verification/python3-failure.json`
- `target/windows-export-verification/baseline-native-lib-tests.log`
- `target/windows-export-verification/native-lib-tests-portable.log`
- `target/windows-export-verification/writer-run-4/report.json`
- `target/windows-export-verification/actual-wasi-run.log`
- `target/windows-export-verification/final-artifact-verification.log`
- `target/windows-export-verification/verification-summary.json`
- `target/windows-export-verification/wasi-0.2.3 Windows 中文/component-input.json`
- `target/windows-export-verification/wasi-0.2.3 Windows 中文/report.json`
- `target/windows-export-verification/wasi-0.2.3 Windows 中文/artifact-verification.json`
- `target/windows-export-verification/wasi-0.2.3 Windows 中文/pdf-independent-verification.json`
- `target/windows-export-verification/wasi-0.2.3 Windows 中文/pdf-extracted-text.txt`

最终产物报告包含组件、PDF、全部导出文件及 verifier 的哈希，便于绑定证据。开发运行方法与依赖见 `tools/wasi-smoke/README.md` 和 `tools/wasi-smoke/requirements-windows.txt`。

## 保留的边界

- 真实 IDE 安装后的 PowerShell 程序批准及菜单交互尚未包含在本记录中。
- 本次没有重新执行 macOS/Linux 环境；其固定 Python 写入方式保持原有行为。
- 既有“覆盖预检之后，其他进程创建同名目标”的并发窗口未在本次修复中扩展处理；后续可增加逐目标覆盖许可，拒绝未经确认的新目标覆盖。
