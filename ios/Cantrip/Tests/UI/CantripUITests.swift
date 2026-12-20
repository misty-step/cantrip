import XCTest

final class CantripUITests: XCTestCase {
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
        app.buttons["account-link"].firstMatch.tap()
        XCTAssertTrue(app.buttons["Scan pairing code"].firstMatch.waitForExistence(timeout: 8))
        capture("Account")
        // The disposable simulator has no rear camera. A failed preview
        // must leave both recovery and a way back to local use.
        app.buttons["Scan pairing code"].firstMatch.tap()
        let retry = app.buttons["Try again"].firstMatch
        XCTAssertTrue(retry.waitForExistence(timeout: 10))
        retry.tap()
        XCTAssertTrue(retry.waitForExistence(timeout: 10))
        capture("Camera recovery")
        app.buttons["Cancel"].firstMatch.tap()
        XCTAssertTrue(app.buttons["Scan pairing code"].firstMatch.waitForExistence(timeout: 8))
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
