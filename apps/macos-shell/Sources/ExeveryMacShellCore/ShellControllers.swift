import Foundation
import GameController

/// The game controllers macOS has connected, for the controller settings.
/// Games read them through the runtime's own SDL, not through this.
extension ShellHTTPBridge {
    /// `GET /controllers`: name, family and battery. What is pressed is read by
    /// the page itself (the browser Gamepad API).
    func handleControllers() -> ShellHTTPResponse {
        let controllers = GCController.controllers().map { controller -> [String: Any] in
            var object: [String: Any] = [
                "name": controller.vendorName ?? controller.productCategory,
                "family": Self.controllerFamily(productCategory: controller.productCategory),
            ]
            if let battery = controller.battery, battery.batteryState != .unknown {
                object["battery_percent"] = Int((battery.batteryLevel * 100).rounded())
                object["charging"] = battery.batteryState == .charging
            }
            return object
        }
        return jsonResponse(statusCode: 200, object: ["ok": true, "controllers": controllers])
    }

    /// Which names its buttons carry.
    public static func controllerFamily(productCategory: String) -> String {
        let category = productCategory.lowercased()
        if category.contains("dualsense") || category.contains("dualshock") { return "playstation" }
        if category.contains("switch") || category.contains("joy-con") || category.contains("nintendo") { return "nintendo" }
        if category.contains("xbox") { return "xbox" }
        return "other"
    }
}
