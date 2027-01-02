//! Print the Swift projection of the launcher recipes.
fn main() {
    let fields = exevery_core::launcher_updates::runner_defaults();
    println!(
        "{}",
        r#"// Generated from runner_policy.luau with cargo run --example runner-policy.
import Foundation

enum RunnerPolicy {
    private static let selected: Data? = ProcessInfo.processInfo.environment["EXEVERY_LAUNCHER_RULES"]?.data(using: .utf8)

    private static func rule<T>(_ name: String, _ fallback: T) -> T {
        guard let selected, selected.count < 65536,
              let rules = try? JSONSerialization.jsonObject(with: selected) as? [String: Any],
              let value = rules[name] as? T else { return fallback }
        return value
    }"#
    );
    let fields: std::collections::BTreeMap<String, serde_json::Value> =
        serde_json::from_value(fields).expect("runner settings");
    for (name, value) in fields {
        println!("    static let {name} = rule(\"{name}\", {value})");
    }
    println!("}}");
}
