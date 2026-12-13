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
        let switcher = UIButton(type: .system)
        switcher.setTitle("Next keyboard", for: .normal)
        switcher.addTarget(self, action: #selector(handleInputModeList(from:with:)), for: .allTouchEvents)
        let refresh = UIButton(type: .system)
        refresh.setTitle("Refresh", for: .normal)
        refresh.addTarget(self, action: #selector(update), for: .touchUpInside)
        insert.setTitle("Insert", for: .normal)
        insert.addTarget(self, action: #selector(insertOnce), for: .touchUpInside)
        prompt.numberOfLines = 2
        prompt.font = .preferredFont(forTextStyle: .body)
        prompt.adjustsFontForContentSizeCategory = true
        let buttons = UIStackView(arrangedSubviews: [switcher, refresh, insert])
        buttons.distribution = .equalSpacing
        let column = UIStackView(arrangedSubviews: [prompt, buttons])
        column.axis = .vertical
        column.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(column)
        let margins = view.layoutMarginsGuide
        NSLayoutConstraint.activate([
            column.topAnchor.constraint(equalTo: margins.topAnchor),
            column.bottomAnchor.constraint(equalTo: margins.bottomAnchor),
            column.leadingAnchor.constraint(equalTo: margins.leadingAnchor),
            column.trailingAnchor.constraint(equalTo: margins.trailingAnchor),
            buttons.heightAnchor.constraint(equalToConstant: 48),
        ])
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
    }

    @objc private func insertOnce() {
        guard hasFullAccess, documentID == textDocumentProxy.documentIdentifier,
              let group = Transfer.container, let pendingID,
              let text = Transfer.claim(pendingID, in: group) else { update(); return }
        textDocumentProxy.insertText(text)
        update()
    }
}
