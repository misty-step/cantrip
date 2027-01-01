import SwiftUI

struct NoteRow: View {
    var title: String
    var date: Date
    var length: String?
    var interrupted: Bool
    var status: String?
    var busy: Bool

    var body: some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 6) {
                Text(title)
                    .font(.control).foregroundStyle(Color.ink)
                    .lineLimit(2).multilineTextAlignment(.leading)
                let stamp = date.formatted(date: .abbreviated, time: .shortened)
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 8) {
                        Text(stamp).fixedSize()
                        Spacer(minLength: 0)
                        if let length { Text(length).font(.metadata).fixedSize() }
                    }
                    Text(length.map { "\(stamp) · \($0)" } ?? stamp)
                }
                .font(.detail).foregroundStyle(Color.muted)
                .multilineTextAlignment(.leading)
                if interrupted {
                    Label("Check audio", systemImage: "exclamationmark.triangle")
                        .font(.detail).foregroundStyle(Color.cantrip)
                }
                if let status {
                    Text(status).font(.detail).multilineTextAlignment(.leading)
                        .foregroundStyle(busy ? Color.muted : Color.cantrip)
                }
            }
            Spacer(minLength: 0)
            if busy {
                ProgressView().accessibilityHidden(true)
            } else {
                Image(systemName: "chevron.right").font(.footnote).foregroundStyle(Color.muted)
                    .accessibilityHidden(true)
            }
        }
        .frame(minHeight: 60)
        .padding(.vertical, 9)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}
