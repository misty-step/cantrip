import AVFoundation
import SwiftUI

/// A camera-only session. Attach the preview layer before the first start.
/// All graph mutation and blocking start/stop calls run on one serial queue.
private final class QRSession: @unchecked Sendable {
    let session = AVCaptureSession()
    let codes = AVCaptureMetadataOutput()
    private let queue = DispatchQueue(label: "cantrip.qr", qos: .userInitiated)

    func start(failed: @escaping @MainActor @Sendable () -> Void) {
        queue.async { [self] in
            guard configure() else { Task { await failed() }; return }
            session.startRunning()
            if !session.isRunning { Task { await failed() } }
        }
    }

    private func configure() -> Bool {
        guard let camera = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back),
              let input = try? AVCaptureDeviceInput(device: camera), session.canAddInput(input) else { return false }
        session.beginConfiguration()
        defer { session.commitConfiguration() }
        if session.canSetSessionPreset(.hd1280x720) { session.sessionPreset = .hd1280x720 }
        session.addInput(input)
        guard session.canAddOutput(codes) else { return false }
        session.addOutput(codes)
        guard codes.availableMetadataObjectTypes.contains(.qr) else { return false }
        codes.metadataObjectTypes = [.qr]
        return true
    }

    func stop() {
        queue.async { [self] in
            codes.setMetadataObjectsDelegate(nil, queue: nil)
            session.stopRunning()
        }
    }
}

struct QRPreview: UIViewRepresentable {
    enum Event { case ready, unavailable, unrelated, code(String) }
    let report: (Event) -> Void

    func makeUIView(context: Context) -> Viewfinder { Viewfinder(report: report) }
    func updateUIView(_ view: Viewfinder, context: Context) { view.report = report }
    static func dismantleUIView(_ view: Viewfinder, coordinator: ()) { view.close() }

    final class Viewfinder: UIView, @preconcurrency AVCaptureMetadataOutputObjectsDelegate {
        override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
        private var preview: AVCaptureVideoPreviewLayer { layer as! AVCaptureVideoPreviewLayer }
        private let camera = QRSession()
        private var observation: NSKeyValueObservation?
        private var started = false
        private var closed = false
        private var visible = false
        var report: (Event) -> Void

        init(report: @escaping (Event) -> Void) {
            self.report = report
            super.init(frame: .zero)
            preview.videoGravity = .resizeAspectFill
            preview.session = camera.session
            camera.codes.setMetadataObjectsDelegate(self, queue: .main)
            observation = preview.observe(\.isPreviewing, options: .new) { [weak self] _, change in
                let ready = change.newValue == true
                Task { @MainActor in self?.visibility(ready) }
            }
        }
        required init?(coder: NSCoder) { nil }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            setNeedsLayout()
        }

        override func layoutSubviews() {
            super.layoutSubviews()
            guard window != nil, !bounds.isEmpty, !closed else { return }
            if !started {
                started = true
                camera.start { [weak self] in self?.fail() }
            } else if visible, let connection = preview.connection {
                let angle: CGFloat = switch window?.windowScene?.effectiveGeometry.interfaceOrientation {
                case .landscapeLeft: 180
                case .landscapeRight: 0
                case .portraitUpsideDown: 270
                default: 90
                }
                if connection.isVideoRotationAngleSupported(angle), connection.videoRotationAngle != angle {
                    connection.videoRotationAngle = angle
                }
            }
        }

        private func visibility(_ ready: Bool) {
            guard !closed else { return }
            if ready {
                visible = true
                setNeedsLayout()
                report(.ready)
            } else if visible { fail() }
        }

        private func fail() {
            guard !closed else { return }
            close()
            report(.unavailable)
        }

        func close() {
            guard !closed else { return }
            closed = true
            observation = nil
            camera.stop()
        }

        func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject],
                            from connection: AVCaptureConnection) {
            guard !closed, visible, window != nil else { return }
            let values = objects.compactMap { ($0 as? AVMetadataMachineReadableCodeObject)?.stringValue }
            if let code = Scan.candidate(in: values) {
                close()
                report(.code(code))
            } else if !values.isEmpty { report(.unrelated) }
        }
    }
}
