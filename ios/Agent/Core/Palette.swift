import SwiftUI

/// 颜色全部来自 shared/palette.json，由资源目录按深浅色切换。名字和用途见 shared/DESIGN.md 第 1 节
enum Palette {
    static let background = Color("Palette/Background")
    static let bubble = Color("Palette/Bubble")
    static let bubbleControl = Color("Palette/BubbleControl")
    static let userBubble = Color("Palette/UserBubble")
    static let userText = Color("Palette/UserText")
    static let accent = Color("Palette/Accent")
    static let accentFill = Color("Palette/AccentFill")
    static let accentEdge = Color("Palette/AccentEdge")
    static let accentText = Color("Palette/AccentText")
    static let link = Color("Palette/Link")
    static let cursor = Color("Palette/Cursor")
    static let dashed = Color("Palette/Dashed")
    static let text = Color("Palette/Text")
    static let textSecondary = Color("Palette/TextSecondary")
    static let placeholder = Color("Palette/Placeholder")
    static let composer = Color("Palette/Composer")
    static let composerEdge = Color("Palette/ComposerEdge")
    static let glassButton = Color("Palette/GlassButton")
    static let namePill = Color("Palette/NamePill")
    static let hairline = Color("Palette/Hairline")
    static let unread = Color("Palette/Unread")
    static let success = Color("Palette/Success")
    static let warning = Color("Palette/Warning")
    static let danger = Color("Palette/Danger")
}
