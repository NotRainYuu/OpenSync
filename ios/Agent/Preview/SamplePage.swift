#if DEBUG
import SwiftUI

/// 界面测试没有服务器，画一张网页当实时画面。只在调试版里有
struct SamplePage: View {
    /// 它在操作时是电脑的宽度，你接管以后是手机的
    let wide: Bool

    private static let ink = Color(red: 0.13, green: 0.16, blue: 0.22)
    private static let brand = Color(red: 0.75, green: 0.16, blue: 0.2)
    private var ink: Color { Self.ink }
    private var brand: Color { Self.brand }

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            HStack {
                Text("D-Ticket").font(.system(size: 20, weight: .bold)).foregroundStyle(.white)
                Spacer()
                Text(wide ? "时刻表    我的车票    登录" : "登录").font(.system(size: 15)).foregroundStyle(.white)
            }
            .padding(.horizontal, 20)
            .frame(height: 60)
            .background(brand)
            VStack(alignment: .leading, spacing: 14) {
                Text("登录以后就能买票").font(.system(size: 24, weight: .bold)).foregroundStyle(ink)
                box("邮箱")
                box("密码")
                Text("登录").font(.system(size: 17, weight: .semibold)).foregroundStyle(.white)
                    .frame(maxWidth: .infinity, minHeight: 48)
                    .background(brand, in: RoundedRectangle(cornerRadius: 8))
                Text("今天的车").font(.system(size: 18, weight: .semibold)).foregroundStyle(ink).padding(.top, 10)
                train("7 次", "曼谷 08:30 → 清迈 19:30")
                train("9 次", "曼谷 18:40 → 清迈 07:15")
                train("13 次", "曼谷 20:05 → 清迈 08:40")
            }
            .frame(maxWidth: wide ? 520 : .infinity, alignment: .leading)
            .padding(.horizontal, 20)
            .frame(maxWidth: .infinity)
            Spacer(minLength: 0)
        }
        .background(.white)
    }

    private func box(_ name: String) -> some View {
        Text(name).font(.system(size: 16)).foregroundStyle(.gray)
            .padding(.horizontal, 14)
            .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading)
            .overlay { RoundedRectangle(cornerRadius: 8).strokeBorder(.gray.opacity(0.5), lineWidth: 1) }
    }

    private func train(_ name: String, _ time: String) -> some View {
        HStack {
            Text(name).font(.system(size: 16, weight: .semibold)).foregroundStyle(ink)
            Spacer()
            Text(time).font(.system(size: 15)).foregroundStyle(ink)
        }
        .padding(.vertical, 8)
    }

    func image(_ size: CGSize) -> UIImage? {
        let r = ImageRenderer(content: frame(width: size.width, height: size.height, alignment: .top).clipped())
        r.scale = 2
        return r.uiImage
    }
}
#endif
