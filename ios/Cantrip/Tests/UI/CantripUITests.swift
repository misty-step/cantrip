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
        XCTAssertTrue(app.buttons["Scan Mac code"].firstMatch.waitForExistence(timeout: 8))
        capture("Account")
        app.navigationBars.buttons.firstMatch.tap()
        app.buttons["Done"].firstMatch.tap()
        app.terminate()
        app.launchArguments.append("--sample-notes")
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

    @MainActor private func capture(_ name: String) {
        let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        shot.name = name
        shot.lifetime = .keepAlways
        add(shot)
    }
}
