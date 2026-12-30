import SwiftUI

struct CardView: View {
    let item: Item
    let card: Card

    var body: some View {
        switch card {
        case let .connect(c): ConnectCardView(item: item, card: c)
        case let .approval(c): ApprovalCardView(item: item, card: c)
        case let .progress(c): ProgressCardView(card: c)
        case let .agenda(c): AgendaCardView(card: c)
        case let .choices(c): ChoicesCardView(item: item, card: c)
        case let .basket(c): BasketCardView(item: item, card: c)
        case let .handoff(c): HandoffCardView(item: item, card: c)
        case let .reminder(c): ReminderCardView(id: c.reminderId)
        case let .sources(c): SourcesCardView(card: c)
        case let .call(c): CallCardView(item: item, card: c)
        case let .browser(c): BrowserCardView(item: item, card: c)
        case .unknown: EmptyView()
        }
    }
}

/// 卡片标题
struct CardTitle: View {
    var text: String
    var icon: String?
    var body: some View {
        HStack(spacing: 10) {
            if let icon { ConnectorIcon(icon: icon, size: 28) }
            Text(text).font(.headline).foregroundStyle(Palette.text).fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// 收成一行的结果：「✓ 已发送」
struct DoneLine: View {
    var text: String
    var note: String?
    var symbol = "checkmark.circle.fill"
    var color = Palette.success

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: symbol).foregroundStyle(color).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(text).font(.body).foregroundStyle(Palette.text)
                if let note { Text(note).font(.footnote).foregroundStyle(Palette.textSecondary) }
            }
            .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }
}

/// 出错的说明：图形加文字，不只靠颜色
struct ProblemLine: View {
    var text: String
    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Image(systemName: "exclamationmark.circle.fill").accessibilityHidden(true)
            Text(text).fixedSize(horizontal: false, vertical: true)
        }
        .font(.subheadline)
        .foregroundStyle(Palette.danger)
        .accessibilityElement(children: .combine)
    }
}

struct Hairline: View {
    var body: some View { Rectangle().fill(Palette.dashed.opacity(0.45)).frame(height: 1).accessibilityHidden(true) }
}
