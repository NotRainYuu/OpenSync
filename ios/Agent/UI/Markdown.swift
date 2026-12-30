import SwiftUI

/// 把回答里的 Markdown 拆成一块一块。只支持聊天里用得到的写法，行内样式交给 AttributedString
enum Markdown {
    enum Block: Equatable {
        case paragraph(AttributedString)
        case heading(Int, AttributedString)
        case list([ListItem])
        case code(String, String)
        case quote([Block])
        case table([[AttributedString]])
        case rule
    }

    struct ListItem: Equatable {
        /// 无序是「•」，有序是「1.」
        var marker: String
        var level: Int
        var text: AttributedString
    }

    /// live：还在往后写，先把没写完的加粗和代码补齐，免得星号闪一下
    static func parse(_ source: String, live: Bool = false) -> [Block] {
        let text = live ? closed(source) : source
        return blocks(text.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n"))
    }

    // MARK: 块

    private static func blocks(_ lines: [String]) -> [Block] {
        var out: [Block] = []
        var i = 0
        while i < lines.count {
            let line = lines[i].trimmingCharacters(in: .whitespaces)
            if line.isEmpty {
                i += 1
            } else if line.hasPrefix("```") || line.hasPrefix("~~~") {
                let fence = String(line.prefix(3))
                let lang = line.dropFirst(3).trimmingCharacters(in: .whitespaces)
                var body: [String] = []
                i += 1
                while i < lines.count, !lines[i].trimmingCharacters(in: .whitespaces).hasPrefix(fence) {
                    body.append(lines[i])
                    i += 1
                }
                i += 1
                out.append(.code(body.joined(separator: "\n"), lang))
            } else if let level = headingLevel(line) {
                let title = line.dropFirst(level).trimmingCharacters(in: .whitespaces)
                out.append(.heading(level, inline(title)))
                i += 1
            } else if isRule(line) {
                out.append(.rule)
                i += 1
            } else if line.hasPrefix(">") {
                var inner: [String] = []
                while i < lines.count {
                    let l = lines[i].trimmingCharacters(in: .whitespaces)
                    guard l.hasPrefix(">") else { break }
                    let rest = l.dropFirst()
                    inner.append(String(rest.hasPrefix(" ") ? rest.dropFirst() : rest))
                    i += 1
                }
                out.append(.quote(blocks(inner)))
            } else if line.contains("|"), i + 1 < lines.count, isTableRule(lines[i + 1]) {
                var rows = [cells(line)]
                i += 2
                while i < lines.count, lines[i].contains("|") {
                    rows.append(cells(lines[i]))
                    i += 1
                }
                let width = rows[0].count
                out.append(.table(rows.map { r in (0..<width).map { inline($0 < r.count ? r[$0] : "") } }))
            } else if marker(lines[i]) != nil {
                out.append(.list(list(lines, &i)))
            } else {
                var para = [line]
                i += 1
                while i < lines.count, !startsBlock(lines[i]) {
                    para.append(lines[i].trimmingCharacters(in: .whitespaces))
                    i += 1
                }
                out.append(.paragraph(inline(para.joined(separator: "\n"))))
            }
        }
        return out
    }

    private static func startsBlock(_ raw: String) -> Bool {
        let l = raw.trimmingCharacters(in: .whitespaces)
        return l.isEmpty || l.hasPrefix("```") || l.hasPrefix("~~~") || l.hasPrefix(">") || headingLevel(l) != nil || isRule(l) || marker(raw) != nil
    }

    private static func headingLevel(_ l: String) -> Int? {
        let n = l.prefix { $0 == "#" }.count
        guard (1...6).contains(n), l.dropFirst(n).first == " " else { return nil }
        return n
    }

    private static func isRule(_ l: String) -> Bool {
        let s = l.filter { $0 != " " }
        guard s.count >= 3, let c = s.first, "-*_".contains(c) else { return false }
        return s.allSatisfy { $0 == c }
    }

    private static func isTableRule(_ raw: String) -> Bool {
        let l = raw.trimmingCharacters(in: .whitespaces)
        return l.contains("-") && l.contains("|") && l.allSatisfy { "|-: ".contains($0) }
    }

    private static func cells(_ raw: String) -> [String] {
        var l = raw.trimmingCharacters(in: .whitespaces)
        if l.hasPrefix("|") { l.removeFirst() }
        if l.hasSuffix("|") { l.removeLast() }
        return l.components(separatedBy: "|").map { $0.trimmingCharacters(in: .whitespaces) }
    }

    /// 一行是不是列表项：缩进几格、什么记号、后面的字
    private static func marker(_ raw: String) -> (indent: Int, mark: String, rest: String)? {
        let indent = raw.prefix { $0 == " " || $0 == "\t" }.reduce(0) { $0 + ($1 == "\t" ? 4 : 1) }
        let l = raw.trimmingCharacters(in: .whitespaces)
        if let c = l.first, "-*+•".contains(c), l.dropFirst().first == " " {
            return (indent, "•", String(l.dropFirst(2)))
        }
        let digits = l.prefix { $0.isASCII && $0.isNumber }
        guard (1...3).contains(digits.count) else { return nil }
        let after = l.dropFirst(digits.count)
        guard let dot = after.first, dot == "." || dot == ")", after.dropFirst().first == " " else { return nil }
        return (indent, "\(digits).", String(after.dropFirst(2)))
    }

    private static func list(_ lines: [String], _ i: inout Int) -> [ListItem] {
        var items: [(marker: String, level: Int, text: String)] = []
        var indents: [Int] = []
        while i < lines.count {
            let raw = lines[i]
            if let m = marker(raw) {
                while let last = indents.last, last > m.indent { indents.removeLast() }
                if indents.last != m.indent { indents.append(m.indent) }
                items.append((m.mark, min(indents.count - 1, 3), m.rest))
                i += 1
            } else if raw.trimmingCharacters(in: .whitespaces).isEmpty {
                // 空一行以后还是列表就接着
                guard i + 1 < lines.count, marker(lines[i + 1]) != nil else { break }
                i += 1
            } else if raw.hasPrefix("  ") || raw.hasPrefix("\t") {
                items[items.count - 1].text += "\n" + raw.trimmingCharacters(in: .whitespaces)
                i += 1
            } else {
                break
            }
        }
        return items.map { ListItem(marker: $0.marker, level: $0.level, text: inline($0.text)) }
    }

    // MARK: 行内

    static func inline(_ s: String) -> AttributedString {
        var a = raw(s)
        // 标准写法里「**注意：**后面」这种紧跟汉字的加粗不算数，这里补上
        if String(a.characters).contains("**") { a = loose(s) }
        autolink(&a)
        for run in a.runs {
            if let intent = run.inlinePresentationIntent, intent.contains(.code) {
                a[run.range].font = Font.callout.monospaced()
                a[run.range].backgroundColor = Palette.bubbleControl
            }
            if run.link != nil {
                // 只变蓝，不画线
                a[run.range].foregroundColor = Palette.link
            }
        }
        return a
    }

    private static func raw(_ s: String) -> AttributedString {
        let o = AttributedString.MarkdownParsingOptions(
            allowsExtendedAttributes: false, interpretedSyntax: .inlineOnlyPreservingWhitespace, failurePolicy: .returnPartiallyParsedIfPossible)
        return (try? AttributedString(markdown: s, options: o)) ?? AttributedString(s)
    }

    private static func loose(_ s: String) -> AttributedString {
        let parts = s.components(separatedBy: "**")
        var out = AttributedString()
        for (n, part) in parts.enumerated() {
            let opens = n % 2 == 1
            if opens, n == parts.count - 1 {
                out += AttributedString("**")
                out += raw(part)
                break
            }
            guard !part.isEmpty else { continue }
            var a = raw(part)
            if opens {
                for run in a.runs {
                    a[run.range].inlinePresentationIntent = (run.inlinePresentationIntent ?? []).union(.stronglyEmphasized)
                }
            }
            out += a
        }
        return out
    }

    private static let links = try? NSDataDetector(types: NSTextCheckingResult.CheckingType.link.rawValue)

    /// 直接写出来的网址也能点
    private static func autolink(_ a: inout AttributedString) {
        let plain = String(a.characters)
        guard plain.contains("http"), let links else { return }
        for m in links.matches(in: plain, range: NSRange(plain.startIndex..., in: plain)) {
            guard let url = m.url, url.scheme == "https" || url.scheme == "http", let r = Range(m.range, in: plain) else { continue }
            let from = a.characters.index(a.startIndex, offsetBy: plain.distance(from: plain.startIndex, to: r.lowerBound))
            let to = a.characters.index(from, offsetBy: plain.distance(from: r.lowerBound, to: r.upperBound))
            if a[from..<to].link == nil { a[from..<to].link = url }
        }
    }

    /// 流式写到一半时，把最后一段没闭合的记号补上
    private static func closed(_ s: String) -> String {
        let fences = s.components(separatedBy: "\n").filter { $0.trimmingCharacters(in: .whitespaces).hasPrefix("```") }.count
        if fences % 2 == 1 { return s }
        let cut = s.range(of: "\n", options: .backwards)?.upperBound ?? s.startIndex
        var last = String(s[cut...])
        if last.trimmingCharacters(in: .whitespaces).allSatisfy({ "*`#->".contains($0) }) { return String(s[..<cut]) }
        while let mark = ["`", "**", "*"].first(where: { last.hasSuffix($0) }), count(mark, last) % 2 == 1 {
            // 刚写出来的开头记号先不显示；成对的（刚好写完的「**重点**」）留着
            last.removeLast(mark.count)
        }
        // 链接写到一半：先只显示名字
        if let open = last.lastIndex(of: "["), !last[open...].contains(")") {
            let rest = last[last.index(after: open)...]
            let end = rest.range(of: "](")?.lowerBound ?? (rest.hasSuffix("]") ? rest.index(before: rest.endIndex) : rest.contains("]") ? nil : rest.endIndex)
            if let end { last = String(last[..<open]) + String(rest[..<end]) }
        }
        if count("`", last) % 2 == 1 { last += "`" }
        if count("**", last) % 2 == 1 { last += "**" }
        return String(s[..<cut]) + last
    }

    private static func count(_ mark: String, _ s: String) -> Int {
        let s = mark == "*" ? s.replacingOccurrences(of: "**", with: "") : s
        return s.components(separatedBy: mark).count - 1
    }
}

// MARK: - 显示

struct MarkdownView: View {
    var blocks: [Markdown.Block]
    /// 正在往后写：新到的字淡入
    var live = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(blocks.enumerated()), id: \.offset) { i, block in
                BlockView(block: block, live: live).padding(.top, i == 0 ? 0 : gap(blocks[i - 1], block))
            }
        }
        .foregroundStyle(Palette.text)
    }

    private func gap(_ a: Markdown.Block, _ b: Markdown.Block) -> CGFloat {
        if case .heading = b { return 18 }
        if case .heading = a { return 8 }
        if case .list = b { return 12 }
        if case .list = a { return 12 }
        return 14
    }
}

private struct BlockView: View {
    var block: Markdown.Block
    var live: Bool

    var body: some View {
        switch block {
        case let .paragraph(t): FreshText(text: t, live: live).bodyText()
        case let .heading(level, t):
            FreshText(text: t, live: live)
                .font(level == 1 ? .title3.bold() : level == 2 ? .title3.weight(.semibold) : .headline)
                .accessibilityAddTraits(.isHeader)
        case let .list(items): ListBlock(items: items, live: live)
        case let .code(text, lang): CodeBlock(text: text, lang: lang)
        case let .quote(inner):
            MarkdownView(blocks: inner, live: live)
                .opacity(0.8)
                .padding(.leading, 13)
                .overlay(alignment: .leading) { Capsule().fill(Palette.dashed).frame(width: 3) }
        case let .table(rows): TableBlock(rows: rows)
        case .rule: Rectangle().fill(Palette.dashed.opacity(0.6)).frame(height: 1).padding(.vertical, 4).accessibilityHidden(true)
        }
    }
}

private struct ListBlock: View {
    var items: [Markdown.ListItem]
    var live: Bool
    /// 截图里圆点到字是 23.5
    @ScaledMetric(relativeTo: .body) private var indent: CGFloat = 23.5

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(items.enumerated()), id: \.offset) { i, item in
                HStack(alignment: .firstTextBaseline, spacing: 0) {
                    Text(item.marker)
                        .monospacedDigit()
                        .frame(minWidth: indent, alignment: item.marker == "•" ? .center : .leading)
                        .fixedSize()
                    FreshText(text: item.text, live: live)
                }
                .bodyText()
                .padding(.leading, CGFloat(item.level) * indent)
                .padding(.top, i == 0 ? 0 : item.level > 0 ? 6 : 10)
                .accessibilityElement(children: .combine)
            }
        }
    }
}

private struct CodeBlock: View {
    var text: String
    var lang: String
    @State private var copied = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(lang.isEmpty ? "代码" : lang).font(.footnote).foregroundStyle(Palette.textSecondary)
                Spacer()
                Button {
                    UIPasteboard.general.string = text
                    copied = true
                    announce("已复制")
                    Task {
                        try? await Task.sleep(for: .seconds(1.5))
                        copied = false
                    }
                } label: {
                    Label(copied ? "已复制" : "复制", systemImage: copied ? "checkmark" : "doc.on.doc")
                        .contentTransition(.symbolEffect(.replace))
                }
                .buttonStyle(QuietTextStyle())
                .sensoryFeedback(.selection, trigger: copied) { _, now in now }
            }
            .padding(.horizontal, 12)
            .padding(.top, 4)
            ScrollView(.horizontal, showsIndicators: false) {
                Text(text)
                    .font(.footnote.monospaced())
                    .lineHeight(.multiple(factor: 1.45))
                    .textSelection(.enabled)
                    .padding(.horizontal, 12)
                    .padding(.bottom, 12)
                    .padding(.top, 2)
            }
        }
        .background(Palette.bubbleControl, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .animation(Motion.tap, value: copied)
    }
}

private struct TableBlock: View {
    var rows: [[AttributedString]]
    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 8) {
                ForEach(Array(rows.enumerated()), id: \.offset) { r, row in
                    GridRow {
                        ForEach(Array(row.enumerated()), id: \.offset) { _, cell in
                            Text(cell).font(r == 0 ? .subheadline.weight(.semibold) : .subheadline).frame(maxWidth: 220, alignment: .leading)
                        }
                    }
                    if r == 0 { Rectangle().fill(Palette.dashed).frame(height: 1).gridCellUnsizedAxes(.horizontal) }
                }
            }
        }
    }
}

// MARK: - 新到的字淡入

/// 已有的字不动，新到的字在原位淡入。写完以后也用同样的方式画，换行的位置才不会变
private struct FreshText: View {
    var text: AttributedString
    var live: Bool
    @State private var arrivals = Arrivals()

    var body: some View {
        if live {
            // 在算这一帧的同时记下新字从哪开始，不然会先亮一下再变淡
            let frames = arrivals.note(text.characters.count)
            TimelineView(.explicit(frames)) { _ in
                Text(text).textRenderer(FadeIn(arrivals: arrivals.list, now: .now))
            }
            .fixedSize(horizontal: false, vertical: true)
        } else {
            Text(text).textRenderer(FadeIn(arrivals: [], now: .distantFuture)).fixedSize(horizontal: false, vertical: true)
        }
    }
}

private struct Arrival {
    var start: Int
    var at: Date
}

private final class Arrivals {
    static let fade = 0.32
    private(set) var list: [Arrival] = []
    private var count = 0

    func note(_ n: Int) -> [Date] {
        let now = Date.now
        if n > count { list.append(Arrival(start: count, at: now)) }
        count = n
        // 淡完的不用再记，留最后一个当边界
        while list.count > 1, now.timeIntervalSince(list[1].at) > Self.fade { list.removeFirst() }
        guard let last = list.last, now.timeIntervalSince(last.at) < Self.fade else { return [now] }
        return stride(from: 0, through: Self.fade + 0.05, by: 1.0 / 60).map { now.addingTimeInterval($0) }
    }
}

private struct FadeIn: TextRenderer {
    var arrivals: [Arrival]
    var now: Date

    private func opacity(_ i: Int) -> Double {
        guard let a = arrivals.last(where: { $0.start <= i }) else { return 1 }
        return min(max(now.timeIntervalSince(a.at) / Arrivals.fade, 0), 1)
    }

    func draw(layout: Text.Layout, in ctx: inout GraphicsContext) {
        let firstFresh = arrivals.first(where: { now.timeIntervalSince($0.at) < Arrivals.fade })?.start ?? .max
        var i = 0
        for line in layout {
            for run in line {
                if i + run.count <= firstFresh {
                    ctx.draw(run)
                    i += run.count
                    continue
                }
                for slice in run {
                    var c = ctx
                    c.opacity = opacity(i)
                    c.draw(slice)
                    i += 1
                }
            }
        }
    }
}
