# Markdown 导出功能对齐验收

正文含中文、English、12345，以及 **粗体**、*斜体*、***粗斜体***、~~删除线~~ 和 `inline_code`。这是 [树深官网](https://treedeep.cn) 和自动链接 https://treedeep.cn，以及 shushen@treedeep.cn。  
这一行是硬换行后的内容，不应与前一行合并。

## 嵌套列表与任务

3. 有序列表从三开始。
   - 无序子项 **加粗**。
     1. 第三级有序子项。
        - 第四级项目。
   - [x] 已完成任务。
   - [ ] 待处理任务。
4. 第二个有序项目。

> 第一层引用，包含 **强调**。
>
> > 第二层引用。
> >
> > - 引用里的列表。
>
> 回到第一层，容器应保持连续灰底。

## 表格与单元格

| 左对齐列 | 居中列 | 右对齐数值 |
|:---|:---:|---:|
| **可编辑表格** | *居中斜体* | 123.45 |
| [单元格链接](https://treedeep.cn) | `cell_code` | 678.90 |
| 一段足够长的中文文本，用于验证表格中的自动换行，不允许溢出单元格或挤压相邻内容。 | 斑马纹 | 1000 |

## 四类代码高亮

```kotlin
@Serializable
data class User(val name: String) {
    fun greet() = "你好，中文"
    // 注释、关键字、函数与类型颜色
    val URL = "https://treedeep.cn"
}
```

```java
public class Main {
    static void main(String[] args) {
        System.out.println("Hello 世界");
    }
}
```

```json
{"name": "树深技术", "enabled": true, "items": [1, 2.5, null]}
```

```shell
# 环境变量只作为文本，不能执行
export NAME="TreeDeep"
echo "$NAME" && pwd
```

```unknown
<script>alert("只显示，不执行")</script>
```

## 图片资源

本地 PNG 图片：

![本地图标](assets/md2other-icon.png)

编码中文、空格和加号文件名：

![编码路径](assets/%E4%B8%AD%E6%96%87%20%E5%9B%BE%E7%89%87+%E7%AC%A6%E5%8F%B7.png?raw=1#image)

SVG 在 Word 中保留矢量，PDF／PNG 与原版边界一致并给出可见提示：

![矢量图](assets/vector.svg)

缺失图片不应让后面的正文丢失：

![图片缺失示例](assets/does-not-exist.png)

## 分隔线

上面的段落之后是 Markdown 分隔线。

---

接下来是独立 HTML 分隔线。

<hr class="explicit">

列表围栏内的 HTML 分隔线必须仍是代码：

- ```html
  <hr>
  ---
  ```

## 二级标题

### 三级标题

#### 四级标题

##### 五级标题

###### 六级标题

END-OF-PARITY-正文末尾标记。所有格式都应保留本句。
