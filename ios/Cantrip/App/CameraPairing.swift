import AVFoundation
import SwiftUI
import VisionKit

struct CameraPairing: View {
    let accept: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var ready = false
    @State private var failed = false

    var body: some View {
        NavigationStack {
            Group {
                if failed {
                    ContentUnavailableView(
                        "Camera unavailable", systemImage: "camera",
                        description: Text("Allow camera access in Settings and try again on your iPhone."))
                } else if ready {
                    Scanner(accept: accept, failed: $failed)
                        .safeAreaInset(edge: .bottom) {
                            Text("Point at the code in Cantrip on your Mac.")
                                .padding().frame(maxWidth: .infinity).background(.regularMaterial)
                        }
                } else {
                    ProgressView("Opening camera…")
                }
            }
            .navigationTitle("Pair with Mac").navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("Cancel") { dismiss() } }
            .task {
                guard DataScannerViewController.isSupported, await AVCaptureDevice.requestAccess(for: .video),
                    DataScannerViewController.isAvailable
                else {
                    failed = true
                    return
                }
                ready = true
            }
        }
    }

    private struct Scanner: UIViewControllerRepresentable {
        let accept: (String) -> Void
        @Binding var failed: Bool
        func makeCoordinator() -> Coordinator { Coordinator(parent: self) }
        func makeUIViewController(context: Context) -> DataScannerViewController {
            let scanner = DataScannerViewController(
                recognizedDataTypes: [.barcode(symbologies: [.qr])],
                recognizesMultipleItems: false, isHighlightingEnabled: true)
            scanner.delegate = context.coordinator
            Task { @MainActor in
                do { try scanner.startScanning() } catch { failed = true }
            }
            return scanner
        }
        func updateUIViewController(_ scanner: DataScannerViewController, context: Context) {}
        static func dismantleUIViewController(_ scanner: DataScannerViewController, coordinator: Coordinator) {
            scanner.stopScanning()
        }
        @MainActor final class Coordinator: NSObject, DataScannerViewControllerDelegate {
            let parent: Scanner
            var finished = false
            init(parent: Scanner) { self.parent = parent }
            func dataScanner(
                _ scanner: DataScannerViewController, didAdd items: [RecognizedItem],
                allItems: [RecognizedItem]
            ) {
                guard !finished else { return }
                for case .barcode(let barcode) in items {
                    guard let code = barcode.payloadStringValue, (try? Scan(code: code)) != nil else { continue }
                    finished = true
                    scanner.stopScanning()
                    parent.accept(code)
                    break
                }
            }
            func dataScanner(
                _ scanner: DataScannerViewController,
                becameUnavailableWithError error: DataScannerViewController.ScanningUnavailable
            ) {
                parent.failed = true
            }
        }
    }
}
