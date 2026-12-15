import UIKit

/// Insertion only. Audio capture and the archive stay in the containing app.
final class KeyboardViewController: UIInputViewController {
    private let prompt = UILabel()
    private let insert = UIButton(type: .system)
    private var pendingID: UUID?
    private var documentID: UUID?
    private var expiry: Task<Void, Never>?

    override func viewDidLoad() {
        super.viewDidLoad()
        Manaburn.register()
        view.backgroundColor = Manaburn.canvas
        view.tintColor = Manaburn.ink

        let mark = UIImageView(image: UIImage(named: "cantrip-currents")?.withRenderingMode(.alwaysTemplate))
        mark.contentMode = .scaleAspectFit
        mark.tintColor = Manaburn.accent
        mark.isAccessibilityElement = false
        prompt.numberOfLines = 3
        prompt.textColor = Manaburn.ink
        prompt.font = Self.font(Manaburn.regular, size: 17)
        prompt.adjustsFontForContentSizeCategory = true
        let preview = UIStackView(arrangedSubviews: [mark, prompt])
        preview.alignment = .center
        preview.spacing = 12
        let switcher = UIButton(type: .system)
        switcher.setImage(UIImage(systemName: "globe"), for: .normal)
        switcher.accessibilityLabel = "Next keyboard"
        switcher.addTarget(self, action: #selector(handleInputModeList(from:with:)), for: .allTouchEvents)
        let refresh = UIButton(type: .system)
        refresh.setTitle("Refresh", for: .normal)
        refresh.addTarget(self, action: #selector(update), for: .touchUpInside)
        insert.setTitle("Insert", for: .normal)
        insert.setTitleColor(Manaburn.canvas, for: .normal)
        insert.setTitleColor(Manaburn.muted, for: .disabled)
        insert.addTarget(self, action: #selector(insertOnce), for: .touchUpInside)
        for button in [insert, refresh] {
            button.titleLabel?.font = Self.font(Manaburn.bold, size: 16)
            button.titleLabel?.adjustsFontForContentSizeCategory = true
            button.layer.cornerRadius = 24
        }
        refresh.backgroundColor = Manaburn.surface
        let buttons = UIStackView(arrangedSubviews: [switcher, refresh, insert])
        buttons.spacing = 12
        let column = UIStackView(arrangedSubviews: [preview, buttons])
        column.axis = .vertical
        column.spacing = 12
        column.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(column)
        let margins = view.layoutMarginsGuide
        NSLayoutConstraint.activate([
            column.topAnchor.constraint(equalTo: margins.topAnchor),
            column.bottomAnchor.constraint(equalTo: margins.bottomAnchor),
            column.leadingAnchor.constraint(equalTo: margins.leadingAnchor),
            column.trailingAnchor.constraint(equalTo: margins.trailingAnchor),
            mark.widthAnchor.constraint(equalToConstant: 32),
            mark.heightAnchor.constraint(equalTo: mark.widthAnchor),
            switcher.widthAnchor.constraint(equalToConstant: 48),
            insert.widthAnchor.constraint(equalTo: refresh.widthAnchor),
            buttons.heightAnchor.constraint(equalToConstant: 48),
        ])
    }

    private static func font(_ name: String, size: CGFloat) -> UIFont {
        let face = UIFont(name: name, size: size) ?? .systemFont(ofSize: size)
        return UIFontMetrics(forTextStyle: .body).scaledFont(for: face, maximumPointSize: 21)
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        update()
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        reset()
    }

    private func reset() {
        expiry?.cancel()
        prompt.text = nil
        pendingID = nil
        documentID = nil
        insert.isEnabled = false
        insert.backgroundColor = Manaburn.surface
    }

    @objc private func update() {
        reset()
        guard hasFullAccess, let group = Transfer.container else {
            prompt.text = "Allow Full Access to insert once, or copy the text from Cantrip."
            return
        }
        guard let offer = Transfer.pending(in: group) else {
            prompt.text = "Open a note in Cantrip and choose Send to keyboard."
            return
        }
        pendingID = offer.id
        documentID = textDocumentProxy.documentIdentifier
        let remaining = max(0, 120 + offer.issued.timeIntervalSinceNow)
        expiry = Task { [weak self] in
            try? await Task.sleep(for: .seconds(remaining))
            if !Task.isCancelled { self?.update() }
        }
        prompt.text = String(offer.text.prefix(120))
        insert.isEnabled = true
        insert.backgroundColor = Manaburn.ink
    }

    @objc private func insertOnce() {
        guard hasFullAccess, documentID == textDocumentProxy.documentIdentifier,
              let group = Transfer.container, let pendingID,
              let text = Transfer.claim(pendingID, in: group) else { update(); return }
        textDocumentProxy.insertText(text)
        update()
    }
}
