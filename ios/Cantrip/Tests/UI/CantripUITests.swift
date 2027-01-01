import XCTest

final class CantripUITests: XCTestCase {
    @MainActor func testCaptureHome() throws {
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launch()
        XCTAssertTrue(app.buttons["Record"].firstMatch.waitForExistence(timeout: 30))
        XCTAssertTrue(app.staticTexts["Saved on this iPhone"].firstMatch.exists)
        XCTAssertFalse(app.staticTexts["Say it once."].firstMatch.exists)
        capture("Capture home")
        app.terminate()
    }

    @MainActor func testReviewPrivacyAndPermission() throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US",
                               "--sample-notes", "--sample-openrouter"]
        app.launch()
        let note = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "Weekend walk")).firstMatch
        XCTAssertTrue(note.waitForExistence(timeout: 15))
        app.buttons["Connections"].firstMatch.tap()
        let link = app.buttons["privacy-link"].firstMatch
        XCTAssertTrue(app.navigationBars["Connections"].waitForExistence(timeout: 8))
        for _ in 0..<3 where !link.exists || !link.isHittable { app.swipeUp() }
        XCTAssertTrue(link.waitForExistence(timeout: 5))
        link.tap()
        XCTAssertTrue(app.staticTexts["Cantrip for iPhone"].firstMatch.waitForExistence(timeout: 5))
        capture("Offline privacy")
        app.navigationBars.buttons.firstMatch.tap()
        app.buttons["Done"].firstMatch.tap()
        note.tap()
        let send = app.buttons["Send transcript to OpenRouter"].firstMatch
        let approve = app.buttons["Send text once"].firstMatch
        for mode in ["Clean", "Elevate"] {
            let model = "google/gemini-helium"
            let tab = app.buttons[mode].firstMatch
            XCTAssertTrue(tab.waitForExistence(timeout: 5))
            tab.tap()
            XCTAssertTrue(send.waitForExistence(timeout: 5))
            if !send.isHittable { app.swipeUp() }
            send.tap()
            let content = app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", mode + " uses Gemini Helium (" + model + ")")).firstMatch
            XCTAssertTrue(content.waitForExistence(timeout: 5))
            XCTAssertTrue(content.label.contains("raw transcript"))
            XCTAssertTrue(content.label.contains("host it selects"))
            capture(mode + " permission")
            app.buttons["Cancel"].firstMatch.tap()
            XCTAssertTrue(approve.waitForNonExistence(timeout: 5))
            let simulated = app.staticTexts["Simulated approval for " + model].firstMatch
            XCTAssertFalse(simulated.exists)
            send.tap()
            XCTAssertTrue(approve.waitForExistence(timeout: 5))
            approve.tap()
            XCTAssertTrue(simulated.waitForExistence(timeout: 5))
        }
        app.navigationBars.buttons.firstMatch.tap()
        app.buttons["Connections"].firstMatch.tap()
        XCTAssertTrue(app.navigationBars["Connections"].waitForExistence(timeout: 5))
        // Nothing is sent for new recordings until a person agrees on this phone.
        let automatic = app.switches["automatic-OpenRouter"].firstMatch
        for _ in 0..<3 where !automatic.exists || !automatic.isHittable { app.swipeUp() }
        XCTAssertFalse(app.switches["automatic-Gemini"].firstMatch.isEnabled)
        let agree = app.buttons["Send new transcripts"].firstMatch
        let knob = automatic.coordinate(withNormalizedOffset: CGVector(dx: 0.92, dy: 0.5))
        for (button, value) in [("Cancel", "0"), ("Send new transcripts", "1")] {
            XCTAssertEqual(automatic.value as? String, "0")
            knob.tap()
            XCTAssertTrue(agree.waitForExistence(timeout: 5))
            capture("New recordings permission")
            app.buttons[button].firstMatch.tap()
            XCTAssertTrue(agree.waitForNonExistence(timeout: 5))
            XCTAssertEqual(automatic.value as? String, value)
            XCTAssertEqual(app.switches["automatic-Gemini"].firstMatch.value as? String, "0")
        }
        capture("New recordings")
        knob.tap()
        XCTAssertFalse(agree.waitForExistence(timeout: 1))
        XCTAssertEqual(automatic.value as? String, "0")
        let clean = app.buttons["model-Clean"].firstMatch
        let elevate = app.buttons["model-Elevate"].firstMatch
        XCTAssertTrue(app.navigationBars["Connections"].waitForExistence(timeout: 5))
        if !elevate.exists || !elevate.isHittable { app.swipeUp() }
        XCTAssertTrue(clean.waitForExistence(timeout: 5))
        XCTAssertTrue(elevate.waitForExistence(timeout: 5))
        capture("Model choices")
        clean.tap()
        app.buttons["GPT-6.1 Terra"].firstMatch.tap()
        app.buttons["Done"].firstMatch.tap()
        app.terminate()
        app.launch()
        XCTAssertTrue(note.waitForExistence(timeout: 15))
        note.tap()
        for (mode, model) in [("Clean", "openai/gpt-6.1-terra"), ("Elevate", "google/gemini-helium")] {
            app.buttons[mode].firstMatch.tap()
            XCTAssertTrue(send.waitForExistence(timeout: 5))
            send.tap()
            XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", model))
                .firstMatch.waitForExistence(timeout: 5))
            app.buttons["Cancel"].firstMatch.tap()
        }
        app.navigationBars.buttons.firstMatch.tap()
        app.buttons["Connections"].firstMatch.tap()
        let local = app.switches["local-only"].firstMatch
        XCTAssertTrue(local.waitForExistence(timeout: 5))
        local.coordinate(withNormalizedOffset: CGVector(dx: 0.92, dy: 0.5)).tap()
        XCTAssertEqual(local.value as? String, "1")
        capture("On device only")
        app.buttons["Done"].firstMatch.tap()
        note.tap()
        app.buttons["Clean"].firstMatch.tap()
        XCTAssertTrue(app.staticTexts["note-text"].firstMatch.waitForExistence(timeout: 5))
        XCTAssertFalse(send.exists)
        app.buttons["Elevate"].firstMatch.tap()
        XCTAssertFalse(send.exists)

        // Restore defaults so another run on this simulator starts independently.
        app.navigationBars.buttons.firstMatch.tap()
        app.buttons["Connections"].firstMatch.tap()
        XCTAssertTrue(local.waitForExistence(timeout: 5))
        local.coordinate(withNormalizedOffset: CGVector(dx: 0.92, dy: 0.5)).tap()
        XCTAssertEqual(local.value as? String, "0")
        if !elevate.exists || !elevate.isHittable { app.swipeUp() }
        clean.tap()
        app.buttons["Gemini Helium"].firstMatch.tap()
        app.buttons["Done"].firstMatch.tap()
        app.terminate()
    }

    @MainActor func testReviewSavedTake() throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launch()
        XCTAssertTrue(app.buttons["Record"].firstMatch.waitForExistence(timeout: 30))
        capture("First launch")
        app.buttons["Connections"].firstMatch.tap()
        XCTAssertTrue(app.buttons["account-link"].firstMatch.waitForExistence(timeout: 8))
        capture("Connections")
        app.buttons["action-button-link"].firstMatch.tap()
        let instructions = app.staticTexts["action-button-instructions"].firstMatch
        XCTAssertTrue(instructions.waitForExistence(timeout: 5))
        XCTAssertTrue(instructions.label.contains("Toggle recording"))
        XCTAssertTrue(app.staticTexts["Microphone"].firstMatch.exists)
        XCTAssertTrue(app.staticTexts["Live Activities"].firstMatch.exists)
        capture("Action button")
        app.navigationBars.buttons.firstMatch.tap()
        app.buttons["account-link"].firstMatch.tap()
        XCTAssertTrue(app.buttons["Scan key or code"].firstMatch.waitForExistence(timeout: 8))
        capture("Account")
        // The disposable simulator has no rear camera. A failed preview
        // must leave both recovery and a way back to local use.
        app.buttons["Scan key or code"].firstMatch.tap()
        let retry = app.buttons["Try again"].firstMatch
        XCTAssertTrue(retry.waitForExistence(timeout: 10))
        retry.tap()
        XCTAssertTrue(retry.waitForExistence(timeout: 10))
        capture("Camera recovery")
        app.buttons["Cancel"].firstMatch.tap()
        XCTAssertTrue(app.buttons["Scan key or code"].firstMatch.waitForExistence(timeout: 8))
        app.navigationBars.buttons.firstMatch.tap()
        app.buttons["Done"].firstMatch.tap()
        app.terminate()
        app.launchArguments += ["--sample-notes", "--sample-pair"]
        app.launch()
        let search = app.buttons["Search notes"].firstMatch
        XCTAssertTrue(search.waitForExistence(timeout: 15))
        let note = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "Weekend walk")).firstMatch
        XCTAssertTrue(note.waitForExistence(timeout: 10))
        capture("Library")
        search.tap()
        let field = app.textFields["note-search"]
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        field.tap()
        field.typeText("letterpress")
        let shared = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "Order the proofs")).firstMatch
        XCTAssertTrue(shared.waitForExistence(timeout: 8))
        XCTAssertTrue(note.waitForNonExistence(timeout: 5))
        shared.tap()
        let incoming = app.staticTexts["shared-transcript"]
        XCTAssertTrue(incoming.waitForExistence(timeout: 5))
        XCTAssertEqual(incoming.label, "Order the proofs on Thursday.")
        app.buttons["copy-shared"].firstMatch.tap()
        XCTAssertTrue(app.buttons["Copied"].firstMatch.waitForExistence(timeout: 5))
        capture("Shared note")
        app.buttons["Done"].firstMatch.tap()
        app.buttons["Clear"].firstMatch.tap()
        field.tap()
        field.typeText("lighthouse")
        XCTAssertTrue(note.waitForExistence(timeout: 10))
        note.tap()
        let text = app.staticTexts["note-text"]
        XCTAssertTrue(text.waitForExistence(timeout: 10))
        XCTAssertTrue(text.label.hasPrefix("So, um"))
        capture("Transcript")
        app.buttons["Clean"].firstMatch.tap()
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", "Let’s meet")).firstMatch.waitForExistence(timeout: 5))
        app.buttons["Elevate"].firstMatch.tap()
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", "Meet me")).firstMatch.waitForExistence(timeout: 5))
        capture("Elevate")
        app.buttons["Raw"].firstMatch.tap()
        XCTAssertTrue(text.label.hasPrefix("So, um"))
        app.buttons["Note options"].firstMatch.tap()
        app.buttons["Rename"].firstMatch.tap()
        let name = app.alerts.textFields.firstMatch
        XCTAssertTrue(name.waitForExistence(timeout: 5))
        name.tap()
        name.typeText(" plans")
        app.alerts.buttons["Save"].tap()
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "label CONTAINS[c] %@", "plans")).firstMatch.waitForExistence(timeout: 8))
        app.terminate()
        app.launchArguments = ["--preview-dark"]
        app.launch()
        XCTAssertTrue(app.buttons.matching(NSPredicate(format: "label CONTAINS[c] %@", "plans")).firstMatch.waitForExistence(timeout: 15))
        capture("Library dark")
    }

    @MainActor func testSignal() throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US", "--sample-meter", "--preview-dark"]
        app.launch()
        XCTAssertTrue(app.buttons["Stop"].firstMatch.waitForExistence(timeout: 20))
        XCTAssertTrue(app.staticTexts["Recording"].firstMatch.waitForExistence(timeout: 12))
        capture("Voice signal")
        XCTAssertTrue(app.staticTexts["No sound detected"].firstMatch.waitForExistence(timeout: 14))
        capture("Silence")
        app.buttons["Stop"].firstMatch.tap()
        XCTAssertTrue(app.buttons["Record"].firstMatch.waitForExistence(timeout: 5))
        capture("Resting signal")
        app.terminate()
    }

    @MainActor private func capture(_ name: String) {
        let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        shot.name = name
        shot.lifetime = .keepAlways
        add(shot)
    }
}
