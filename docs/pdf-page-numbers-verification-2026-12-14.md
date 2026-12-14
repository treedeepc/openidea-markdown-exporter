# PDF 页码验证记录 · 2026-12-14

## 结论与验证范围

Markdown Exporter 0.2.4 新增中英文设置“PDF 页码”（`pdfPageNumbers`），默认开启，可关闭。实际 Windows WASI 导出已验证 10 页、单页、空文档和原有复杂文档；页码使用最终生成的页数，首页为 `1/N`，末页为 `N/N`。6 份 PDF 共 26 页均经过独立 PDFium 实际渲染。

本记录覆盖最终组件、隔离宿主调用和生成的文件。真实已安装 IDE 的设置界面、设置持久化和安装升级仍属于单独的 GUI 验收。本轮未操作真实 IDE、安装插件、修改授权记录或使用真实用户文档。

## 实现选择

- 设置位于目录／书签选项旁，英文原文和 `zh-CN` 翻译齐全。仅 PDF 导出读取该设置，缺省值为 `true`。
- 先完成现有正文的 Unicode 映射修复，再通过 PDF 对象 API 为每一页附加独立页脚内容流。未使用 PDF 字节或字符串替换。
- 页脚使用独立 `MdgoPageNumber` 字体资源：9 pt Helvetica，ASCII 数字和斜杠。以字体实际 advance widths 计算居中，`1/10` 和 `10/10` 分别使用各自宽度。
- 内容流用 `q/Q` 隔离，显式设置字体、颜色、文本矩阵、字距、水平缩放和文本呈现状态。原有正文的 CJK 字体与 ToUnicode 映射不变。
- 页脚基线位于距底边 9 mm 的位置，使用原有 18 mm 底部留白；不改变共享布局或正文分页。总页数来自最终实际页面列表。
- 关闭时不创建页脚字体和页脚内容流。空文档保持有效的单页 PDF：开启时为 `1/1`，关闭时无页码。
- Unicode 回归辅助代码仅跳过明确的独立页码字体；正文或 CJK 字体缺失映射仍然使测试失败。

## 最终组件与运行环境

- 插件版本：`0.2.4`。
- `dist/plugin.wasm` 大小：**14,788,752 字节**。
- 组件 SHA-256：`0c1107b905983b6dfbe6ac17f449dd77edf589990f0bdb5487aa0231889883c8`。
- 官方 CLI 构建和组件检查通过。
- 实际运行时使用官方 OpenIDEA v0.1.59 / API 1.22，SDK 固定提交为 `d63a0b9f5c0ceb86777fb662656c304871606fb2`。
- 独立测试项目的路径包含空格和中文，实际二进制写入调用系统 PowerShell。没有授予 Python 进程能力或更改插件原生权限声明。
- 保留官方默认运行时限制，包括 256 MiB 线性内存、普通调用 50 亿 fuel / 5 秒，以及正式任务机制下的 60 秒后台预算。

## 原生测试

在 Windows 上使用已有 Cargo 缓存执行：

```text
cargo test --lib --locked --offline --jobs 2
```

结果为 **66 通过，0 失败，0 忽略**。新增测试覆盖设置缺省开启、显式开启和关闭；实际 10 页 PDF 的页码、居中及正文流保持一致；单页和空文档的 `1/1` 与关闭分支。全部既有正文 Unicode、图片、导航、导出和权限测试继续通过。

## 实际 WASI 产物

| 实际文件 | 页数 | 设置 | 结果 |
|---|---:|---|---|
| `numbers-ten.pdf` | 10 | 缺省开启 | `1/10` 至 `10/10` 全部正确 |
| `numbers-off.pdf` | 10 | 关闭 | 无页脚字体、内容或底部可见文字 |
| `numbers-single.pdf` | 1 | 显式开启 | `1/1` |
| `numbers-empty.pdf` | 1 | 缺省开启 | `1/1` |
| `numbers-empty-off.pdf` | 1 | 关闭 | 有效空白 PDF，无页码 |
| `rich.pdf` | 3 | 缺省开启 | `1/3` 至 `3/3`，正文和书签保留 |

10 页 fixture 含 300 个中文段落、各段独立 TOKEN，以及源文中的普通 CJK 字符和部首别名 `一文网 ⼀⽂⽹`。独立提取确认全部保留。开关两份 PDF 每一页的正文内容流逐字节相同，页数相同。

复杂 fixture 的 PDF 保留全部 55 行中文表格、末尾 `TOKEN-END-55`、样式文字和 4 个书签；目录层级为 2。原生 lopdf 提供页面／对象／绘制操作／书签结构检查，其中文提取能力不足的字段不作为全文验收；同一个实际 PDF 由 pypdf 严格验证中文和尾标。

## 坐标、独立渲染和视觉检查

独立工具版本：pypdf **7.3.1**、pypdfium2 **5.15.2**、PDFium **159.0.8149.0@sourcebuild-toolchained**、Pillow **13.0.0**。这些是开发验收依赖，Windows 插件运行不需要 Python 或上述包。

坐标单位为 pt，原点在 PDF 页面左下角：

| 页码 | 文本起点 X | 基线 Y | 字体 advance width |
|---|---:|---:|---:|
| `1/10` | 288.8808 | 25.511812 | 17.514 |
| `10/10` | 286.37878 | 25.511812 | 22.518 |
| `1/1` | 291.38278 | 25.511812 | 12.510 |

各页实际 advance 居中的最大误差为 **0.000035 pt**。PDFium 独立获取可见字形边界，字形墨迹中心的最大偏差为 **0.334 pt 以内**，对应正常字形左右留白。以 `1/10` 为例，实际字形边界为 `[289.861786, 25.412811, 305.962799, 32.063812]`；字形顶部仍位于原有底部留白内，低于正文区域边界 51.023624 pt。

全部 26 页按 1.5 倍比例实际渲染为 893 × 1263 像素，检查底部留白仅在开启时出现文字。每份 PDF 保存首页／末页 PNG。实际查看了 10 页文档的首页和末页：中文正文可见，`1/10` 与 `10/10` 在页面底部居中，未遮盖正文。

## 其他格式回归

- 同一输入在 PDF 页码设置开／关后，PNG 长图与 HTML 导出文件逐字节相同，DOCX 的所有 ZIP 包内文件逐一相同。
- PNG 长图仍通过 72 / 300 DPI 全解码及逐块 CRC；150 DPI 分页输出 3 张图，每张 1,241 × 1,754 像素。
- DOCX 仍通过 ZIP CRC、全部 XML／relationships 解析、目录字段、3 个重复表头、跨列、超链接、PNG／SVG 和末尾标记检查。
- 已有 DOCX 的覆盖拒绝／同意两分支仍实际执行，确认次数恰为 2。

## 关键产物哈希

| 文件 | SHA-256 |
|---|---|
| `numbers-ten.pdf` | `3c28bdd456c8463fa98f309d3180a0171744b217e7095da05b96411db378754e` |
| `numbers-off.pdf` | `5b50f3b6c853ab576c3053f5ec824714ce07f7e937969675824431c74e5dc345` |
| `rich.pdf` | `4a177ec71c6ea5a40ea5d8e9cf1d20e62ddc6d07132691635090f4d8ee1e9e83` |

全部产物的 SHA-256、解析器版本、每页实际字形边界、标签和渲染状态均保存在 JSON 报告中。

## 证据与复现

证据在此工作树的忽略目录中；下列均为仓库相对路径：

- `target/pdf-page-number-verification/native-tests.log`
- `target/pdf-page-number-verification/component-build.log`
- `target/pdf-page-number-verification/actual-wasi-run.log`
- `target/pdf-page-number-verification/final-artifact-verification.log`

以下文件位于 `target/pdf-page-number-verification/wasi-0.2.4 Windows 中文/`：

- `component-input.json`：实际输入组件快照和哈希。
- `report.json`：官方运行时的真实导出结果。
- `artifact-verification.json`：最终独立产物验收，状态 `PASS`。
- `pdf-independent-verification.json`、`pdf-extracted-text.txt`：复杂 PDF 的中文、尾标和目录。
- `pdf-page-number-verification.json`：全部 6 份 PDF 的页码、字体、坐标、边界、提取和渲染。
- `numbers-ten.pdf`、`numbers-off.pdf`、`numbers-single.pdf`、`numbers-empty.pdf`、`numbers-empty-off.pdf`、`rich.pdf`。
- `previews/numbers-ten-page-01.png`、`previews/numbers-ten-page-10.png`：实际首页／末页预览；其他 PDF 的预览也在同一目录。

首次运行的实际组件导出已经成功；新增独立检查脚本曾错误地按布尔值判断 pypdf 的 ContentStream 是否存在，导致验收脚本误报。修正为明确检查 `is not None` 后，工作树最新 verifier 对同一组未改动的导出文件再次检查，退出码为 **0**，最终状态 **PASS**。没有为此修改产品代码、重建组件或重新生成 PDF。

最终 `verify-artifacts.py` SHA-256：`962971146221b6ce9cb4355acf66a920507a9ea672e309512931e0dda2cb577f`。

开发依赖和 Windows 复现命令见 `tools/wasi-smoke/README.md`。实际运行脚本要求新的输出目录，保留输入组件快照和所有产物，不删除旧证据。

## 验证边界

- 真实 IDE 设置界面和设置持久化未通过 GUI 操作验收；本次通过正式组件宿主 setting 接口分别输入缺省、开启和关闭值。
- 本次没有重新执行 macOS/Linux；页脚实现位于共同的 PDF 渲染代码，平台 writer 保持原有实现。
- DOCX 检查是文件结构与内容检查，未将其表述为 Microsoft Word GUI 排版验收。
