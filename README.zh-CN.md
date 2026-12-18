# Markdown Exporter for OpenIDEA

[English](README.md) · [简体中文](README.zh-CN.md)

**作者：TreeDeep <shushen@treedeep.cn>**

**官网：https://treedeep.cn**

**插件 ID：treedeep.mdgo**

**版本：0.2.9 · 最低插件 API：1.22（OpenIDEA 0.1.59）**

**源码：** https://github.com/treedeepc/openidea-markdown-exporter

**许可：** MIT（原创源码）；字体和第三方组件保留各自授权，详见 [NOTICE.md](NOTICE.md)。

将 Markdown 导出为 **带目录导航（层级标题书签）的 PDF**、**PNG 长图或分页图片**、**带自动目录的可编辑 Word 文档**，或离线 HTML。插件介绍、更新日志、原生导出菜单和设置文案支持英文与简体中文，并随 IDE 语言切换。

PDF、PNG、Word 以原 md2other 的实际实现为功能基准，使用共享的富文本模型。转换在本机进行，不需要 Chrome、Pandoc、Office、Java 或在线转换服务。Windows 使用系统自带的 PowerShell 完成经过 IDE 授权的二进制原子写入，不需要安装 Python；macOS 和 Linux 保留 Python 3 写入方式。渲染和 PNG 压缩均在插件内部完成。


## 搭配使用文档库、Atlas 和 Markdown 导出器

在**文档库**中打开 `首页.md`，用 `[第一篇笔记](笔记/第一篇笔记.md)` 链接笔记。在项目树中右键点击首页或目录，选择 **Atlas：分析当前**，查看链接和反向引用。打开准备分享的笔记，用 **Markdown 导出器** 生成 PDF、PNG、可编辑 Word 或离线 HTML。

三款插件可单独安装，通过项目中的普通 Markdown 文件配合使用。加密的 `.oivault` 文件不参与关系分析或导出。

## 添加水印

在“导出设置”中开启水印，输入单行文字，或选择图片模式并点击“导入水印图片…”。从当前项目选择 PNG 或 JPEG（最多 4 MiB、800 万像素、最长边 8192 像素）。图片保存在本机插件存储中，所有项目共用一张，可随时移除。

可调整方向、不透明度和排列方式。平铺密度每张 A4 页目标为 2、6、12 或 24 个。水印大小独立于平铺密度。文字小、中、大分别为 12、20、32 磅，图片长边分别为 120、200、320 磅。平铺水印保持所选大小，沿文字方向铺满页面，超出页边的部分自动裁剪。居中水印按需缩小。平铺水印沿文字垂直方向留白，默认间隔为字号的两倍。可在“水印行距”中选择紧凑、标准、宽松或加宽。 PDF 和分页 PNG 逐页显示水印，长图分段重复。Word 将水印放在页眉的正文下方，图片或不透明背景可能遮挡水印。HTML 不加水印。

## 通过 MCP 导出

宿主必须在启动插件时声明单项目根隔离能力 mcp.project-root-isolation.v1。缺少该能力时，MCP 仅允许查询状态和移除已保存的水印图片，菜单导出和设置仍可使用。

在 OpenIDEA 的 MCP 服务器启用 MDGo 工具。使用 status 查询当前设置，export 导出文件，watermark_image 管理已保存的水印图片。单次导出可以指定独立水印，默认禁止覆盖。

`treedeep_mdgo__status` · `treedeep_mdgo__export` · `treedeep_mdgo__watermark_image`

```json
{"path":"docs/guide.md","format":"pdf","watermark":{"text":"DRAFT","placement":"Tiled","opacity":15}}
```

## 使用

在 Markdown **源码编辑区**中右键，或在编辑器页签／项目树中右键单个 `.md`、`.markdown` 文件：

- **导出 Markdown**：PDF、Word DOCX、HTML，以及导出设置。
- **导出 PNG 长图**：直接选择 72、96、150、200 或 300 DPI。
- **导出 PNG 分页**：直接选择 72、96、150、200 或 300 DPI。

OpenIDEA 0.1.59 的 Markdown 预览正文未提供插件右键扩展点。预览时可在该文件的页签／项目树中右键，或切回源码编辑区使用以上菜单。源码编辑区按当前编辑器确定文件，页签和项目树按右键目标确定文件；无效目标不会改为导出其它活动文件。

格式与清晰度通过原生菜单选择，不使用搜索输入框，也不弹出导出目录输入框。所有输出默认位于当前 Markdown 文件目录：

    docs/readme.md
    docs/readme.pdf
    docs/readme.png
    docs/readme-001.png
    docs/readme-002.png
    docs/readme.docx
    docs/readme.html

同名文件存在时先确认覆盖。编辑器中尚未保存的内容会用于导出。分页图片采用当前目录中的编号文件，以遵循本插件的默认导出目录要求。

“导出设置”中可调整默认 PNG 清晰度（默认 150 DPI）、“目录／书签”和“PDF 页码”（后两项默认开启）。命令搜索中的默认 PNG 命令使用该设置，右键菜单的 DPI 选项始终使用所选数值。

## PDF、PNG、Word 的内容能力

- 标题、段落、中文与英文混排、粗体、斜体、粗斜体、删除线、行内代码、换行及链接。
- 多层有序／无序列表、有序列表起始编号、任务项、嵌套引用与分隔线。
- 真实表格单元格、对齐、表头、边框、斑马纹，以及原 Flexmark 表格的多行表头、跨列、表格标题和额外数据列。
- Kotlin、Java、JSON、shell 的离线代码高亮；未知语言保留原文。
- 本地及 data URI 图片；经过 IDE 授权的 HTTP(S) 图片。缺失或失败图片显示占位提示，其他内容继续导出。
- 原始 HTML 作为文字显示；独立 HTML 水平线与代码围栏中的文本分别处理，不执行 Markdown 中的脚本。

### PDF：层级标题书签目录导航

A4、18 mm 页边距、内置完整中文常规与粗体字体。文字保持可搜索、选择和复制；字体按实际使用字形子集化。标题生成层级书签并定位至对应页面和坐标。目录导航位于 PDF 阅读器侧栏，不额外插入正文目录页。支持链接。分页尽量避免标题与首段分离，表格跨页重复表头。

“PDF 页码”在每页底部原有留白中居中显示“当前页／实际总页数”，例如 **1/10**、**2/10**，直至 **10/10**；单页和空文档显示 **1/1**。关闭该设置即可不生成页脚。该选项仅用于 PDF，与标题书签独立，不改变正文分页，也不影响 PNG、Word 和 HTML 输出。

### PNG：长图与分页导出

使用与 PDF 相同的富文本排版。分页模式输出 A4 图片；长图按实际内容连续排版，不拼接带上下页边距的 A4 截图。五档 DPI 均可直接选择；图片记录物理清晰度信息。采用分段绘制和编码，避免为整张长图分配大画布。

### Word：可编辑文档与自动目录

输出结构化 DOCX，段落、文字、表格与链接可编辑。支持标题导航、1–3 级标题的自动目录域、重复表头、跨列单元格、代码颜色及内嵌图片。文档带有打开时更新目录域的标记；若 Word 未自动显示目录内容和页码，可在 Word 中更新目录。字体由 Word 按系统可用字体与文档备用名称匹配。

“目录／书签”设置控制 PDF 层级标题书签与 Word 自动目录。

SVG 与原 md2other 的支持范围一致：**Word 保留 SVG 矢量资源；PDF、PNG 不栅格化 SVG，会在原位置显示提示**。原版也没有数学公式或 Mermaid 渲染功能。

## 图片和权限

必需权限为 `project.read`、`editor.read`、`project.write`，且项目需受信任。导出 PDF、PNG、DOCX 时，请在“设置 › 插件”中授予当前平台的可选进程权限：Windows 为 `process:powershell.exe`，macOS/Linux 为 `process:python3`。Windows 使用系统自带 PowerShell，无需安装或配置 Python。旧版 Windows 插件升级后，即使之前勾选了 Python 权限，也需要正式授予新的 PowerShell 权限。HTML 导出不需要这两项进程权限。

二进制写入使用固定脚本，不访问网络。路径和文件内容仅作为数据传入，不拼接到可执行代码。写入器检查项目边界，拒绝符号链接和 Windows 目录联接，并通过临时文件原子替换；已有输出仍需确认覆盖。

网络图片权限为可选。HTTPS 图片由 IDE 按主机请求授权；普通外网 HTTP 图片需在“允许的 HTTP 图片主机”中明确填写主机并授予相应权限。项目外图片和未批准的网络地址仍遵守 IDE 边界；没有授权时使用可见占位提示。二进制写入器不会绕过这些权限。

图片路径支持相对路径、项目内绝对路径、file URI、UTF-8 百分号编码、空格与加号。网络图片最多四路，单图传输 10 秒、批次传输 30 秒；等待用户域名授权不计入传输时间。每张原图最多 15 MiB，累计资源最多 32 MiB；栅格资源另有尺寸和解码内存保护。

OpenIDEA 的 Wasm 运行内存有限。长图最多 30,000 像素高；单个二进制导出文件最多 32 MiB，单批 PNG 压缩结果最多 64 MiB。触及保护上限会明确提示降低 DPI、缩小图片或拆分文档。HTML 使用 IDE 文本写入 API，单文件上限为 16 MiB。

## 构建与验证

要求 Rust、wasm32-wasip2 目标，以及与 OpenIDEA 0.1.59 相符的 openidea-plugin 工具。

    cargo fmt --all --check
    cargo test --lib
    openidea-plugin build
    openidea-plugin check
    openidea-plugin pack . --out treedeep.mdgo-0.2.9.oiplugin

开发目录仍可通过 openidea-plugin link 注册，然后在 IDE 的插件设置中重新扫描／重载。无签名包用于本地安装；独立签名包需要市场索引已登记 treedeep 的发布者公钥。

examples/parity_export.rs 和 tests/fixtures 提供真实文件生成与结构验证；验证报告区分原生渲染、官方 Wasm 运行时执行及 IDE 界面操作。安装包不包含测试、样例、构建缓存、原 Kotlin 项目、Java 运行时或 Rust 源码。

图标沿用原 md2other 的明暗主题资源。内置 Noto Sans SC 常规、粗体均以无损 Brotli 压缩保存，保留完整字形；字体许可证见下方随包附带文本。

## Noto Sans SC 字体许可证

Copyright 2014-2021 Adobe (http://www.adobe.com/), with Reserved Font Name 'Source'

This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
https://scripts.sil.org/OFL


-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.


## printpdf MIT 许可证

MIT License

Copyright (c) 2017 Felix Schütt

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.


## 正式发布

官方社区仓库只允许不含点的发布者 ID；首次发行使用 `treedeep.mdgo`（publisher 为 `treedeep`），不是开发阶段使用的 `cn.treedeep.mdgo`。这会被 OpenIDEA 识别为一个新的插件 ID。

GitHub Release： https://github.com/treedeepc/openidea-markdown-exporter/releases/tag/v0.2.0

官方社区登记见 https://github.com/l0ng-ai/openidea-plugins 。**进程权限需要用户在 IDE 中明确授权。** Windows 授予 `process:powershell.exe`，macOS/Linux 授予 `process:python3`。本插件仅通过批准的程序，在受信任项目内使用固定脚本原子写入二进制文件，不获取网络内容。
