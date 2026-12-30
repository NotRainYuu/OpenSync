import SwiftUI
import UIKit

/// 键盘上面那一条：在这里打字，送到网页里光标所在的那一格
struct InputBar: View {
    let focus: LivePage.Focus
    /// 换了一格就变，字从头来
    let turn: Int
    let button: String
    /// 停手一会儿送一次
    let typed: @MainActor (String) -> Void
    let go: @MainActor (String) -> Void
    let hide: @MainActor () -> Void

    @State private var text = ""
    /// 网页里已经是这样了，不用再送
    @State private var sent = ""
    /// 拼音还没选字
    @State private var composing = false
    @State private var later: Task<Void, Never>?
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !focus.label.isEmpty {
                Text(focus.label).font(.footnote).foregroundStyle(Palette.textSecondary).lineLimit(1).padding(.leading, 54)
            }
            HStack(alignment: .bottom, spacing: 6) {
                Button {
                    if text != sent { finish(typed) }
                    hide()
                } label: {
                    Image(systemName: "keyboard.chevron.compact.down").font(.system(size: 17)).frame(width: 40, height: 44).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .foregroundStyle(Palette.text)
                .accessibilityLabel("收起键盘")
                field
                    .padding(.horizontal, 12)
                    .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                    .background(Palette.bubbleControl, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                Button(button) { finish(go) }
                    .buttonStyle(PillStyle(kind: .strong, wide: false, height: 44))
                    .accessibilityIdentifier("live.go")
            }
        }
        .padding(8)
        .floating(RoundedRectangle(cornerRadius: 24, style: .continuous), solid: Palette.composer, interactive: false)
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .onChange(of: turn, initial: true) { _, _ in
            later?.cancel()
            sent = focus.value ?? ""
            text = sent
        }
        .onChange(of: text) { _, _ in wait() }
        .onChange(of: composing) { _, _ in wait() }
    }

    @ViewBuilder private var field: some View {
        if focus.kind == .multi {
            TextField("输入", text: $text, axis: .vertical)
                .font(.body)
                .foregroundStyle(Palette.text)
                .tint(Palette.cursor)
                .lineLimit(1...4)
                .padding(.vertical, 10)
                .focused($focused)
                .onAppear { focused = true }
                .accessibilityIdentifier("live.field")
        } else {
            TypeField(text: $text, composing: $composing, kind: focus.kind, label: focus.label) { finish(go) }
        }
    }

    private func wait() {
        later?.cancel()
        guard text != sent, !composing else { return }
        later = Task {
            try? await Task.sleep(for: .milliseconds(250))
            if !Task.isCancelled { finish(typed) }
        }
    }

    private func finish(_ use: @MainActor (String) -> Void) {
        later?.cancel()
        sent = text
        use(text)
    }
}

/// 系统的单行输入框。网页里跳到下一格时还是同一个，只换键盘的样子，不会先收下去再弹出来
private struct TypeField: UIViewRepresentable {
    @Binding var text: String
    @Binding var composing: Bool
    let kind: LivePage.Focus.Kind
    let label: String
    let go: @MainActor () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> Box {
        let f = Box()
        f.font = .preferredFont(forTextStyle: .body)
        f.adjustsFontForContentSizeCategory = true
        f.textColor = UIColor(Palette.text)
        f.tintColor = UIColor(Palette.cursor)
        f.autocapitalizationType = .none
        f.spellCheckingType = .no
        f.enablesReturnKeyAutomatically = false
        f.setContentHuggingPriority(.defaultLow, for: .horizontal)
        f.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        f.setContentHuggingPriority(.required, for: .vertical)
        f.delegate = context.coordinator
        f.addTarget(context.coordinator, action: #selector(Coordinator.changed(_:)), for: .editingChanged)
        f.accessibilityIdentifier = "live.field"
        dress(f)
        return f
    }

    func updateUIView(_ f: Box, context: Context) {
        let before = context.coordinator.parent.kind
        context.coordinator.parent = self
        f.accessibilityLabel = label.isEmpty ? "输入" : label
        if before != kind { dress(f) }
        // 拼音还没选字时不能动它
        if f.markedTextRange == nil, f.text != text { f.text = text }
    }

    private func dress(_ f: Box) {
        f.isSecureTextEntry = kind == .password
        f.autocorrectionType = kind == .text || kind == .search ? .default : .no
        switch kind {
        case .email: f.keyboardType = .emailAddress
        case .tel: f.keyboardType = .phonePad
        case .number: f.keyboardType = .decimalPad
        case .code: f.keyboardType = .numberPad
        case .url: f.keyboardType = .webSearch
        default: f.keyboardType = .default
        }
        switch kind {
        case .email: f.textContentType = .emailAddress
        case .tel: f.textContentType = .telephoneNumber
        case .password: f.textContentType = .password
        case .code: f.textContentType = .oneTimeCode
        default: f.textContentType = nil
        }
        switch kind {
        case .search: f.returnKeyType = .search
        case .url: f.returnKeyType = .go
        case .password, .code: f.returnKeyType = .done
        default: f.returnKeyType = .next
        }
        f.reloadInputViews()
    }

    /// 一出现就把键盘叫出来
    final class Box: UITextField {
        override func didMoveToWindow() {
            super.didMoveToWindow()
            if window != nil { becomeFirstResponder() }
        }
    }

    @MainActor
    final class Coordinator: NSObject, UITextFieldDelegate {
        var parent: TypeField
        init(_ parent: TypeField) { self.parent = parent }

        @objc func changed(_ f: UITextField) {
            parent.composing = f.markedTextRange != nil
            parent.text = f.text ?? ""
        }

        func textFieldShouldReturn(_ f: UITextField) -> Bool {
            parent.go()
            return false
        }
    }
}
