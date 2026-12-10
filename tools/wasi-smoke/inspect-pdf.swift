import Foundation
import PDFKit
guard CommandLine.arguments.count == 2,
      let pdf = PDFDocument(url: URL(fileURLWithPath: CommandLine.arguments[1])) else {
    fputs("PDFKit could not open PDF\n", stderr)
    exit(1)
}
let text = pdf.string ?? ""
guard text.contains("TOKEN-END-55"), text.contains("中文内容") else {
    fputs("PDF lost final token or Chinese table text\n", stderr)
    exit(2)
}
let first = pdf.page(at: 0)?.bounds(for: .mediaBox) ?? .zero
let value: [String: Any] = [
    "pages": pdf.pageCount, "text_characters": text.count,
    "final_token": true, "chinese_table_text": true,
    "outline_roots": pdf.outlineRoot?.numberOfChildren ?? 0,
    "page_width_points": first.width, "page_height_points": first.height,
]
let data = try JSONSerialization.data(withJSONObject: value, options: [.sortedKeys])
print(String(data: data, encoding: .utf8)!)
