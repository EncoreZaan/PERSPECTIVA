// The pointer of a trackpad on the simulated iPad, then the iPad laid down. Only Apple's own tool gives
// one, and it is only written in Swift. Places are those of touch.py.
import XCTest

final class Pointer: XCTestCase {
    let app = XCUIApplication(bundleIdentifier: "io.github.encorezaan.perspectiva")

    func at(_ x: Double, _ y: Double) -> XCUICoordinate {
        app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: x, dy: y))
    }

    /// Pictures of the screen, which must differ from the one before.
    func look(_ name: String, after: Data? = nil) throws -> Data {
        sleep(2)
        let data = app.screenshot().pngRepresentation
        let folder = try XCTUnwrap(ProcessInfo.processInfo.environment["PICTURES"])
        try data.write(to: URL(fileURLWithPath: folder).appendingPathComponent("\(name).png"))
        if let after { XCTAssertNotEqual(data, after, name) }
        return data
    }

    func testPointer() throws {
        app.activate()
        XCTAssert(XCUIDevice.shared.supportsPointerInteraction)
        var last = try look("pointer-before")
        at(228, 159).hover()
        // The simulator may tell of the pointer only later.
        last = try look("pointer-hover")
        at(228, 159).click()
        last = try look("pointer-click", after: last)
        at(150, 900).click(forDuration: 0.2, thenDragTo: at(500, 850))
        last = try look("pointer-drawn", after: last)
        at(350, 650).scroll(byDeltaX: -60, deltaY: -200)
        last = try look("pointer-paper", after: last)
        at(870, 900).scroll(byDeltaX: 0, deltaY: 300)
        last = try look("pointer-panel", after: last)
        XCUIDevice.shared.orientation = .landscapeLeft
        _ = try look("landscape", after: last)
    }
}
