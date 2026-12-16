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
                Text(length.map { "\(stamp)  ·  \($0)" } ?? stamp)
                    .font(.metadata).foregroundStyle(Color.muted)
                if interrupted {
                    Label("Interrupted", systemImage: "exclamationmark.triangle")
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
        .padding(.vertical, 5)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}
