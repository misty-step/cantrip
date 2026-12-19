import SwiftUI

/// The same plain text is used for the offline copy and the public policy draft.
struct PhonePrivacy: View {
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                if let url = Bundle.main.url(forResource: "iPhonePrivacy", withExtension: "txt"),
                   let policy = try? String(contentsOf: url, encoding: .utf8) {
                    ForEach(policy.components(separatedBy: "\n\n"), id: \.self) { block in
                        if block.hasPrefix("# ") {
                            Text(String(block.dropFirst(2))).font(.heading)
                                .accessibilityAddTraits(.isHeader)
                        } else {
                            Text(block).font(.body)
                        }
                    }
                } else {
                    Text("Couldn’t open the policy. Contact Misty Step at hello@mistystep.io.")
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .foregroundStyle(Color.ink)
            .textSelection(.enabled)
            .padding(20)
        }
        .background(Color.canvas)
        .navigationTitle("Privacy policy")
        .navigationBarTitleDisplayMode(.inline)
    }
}
