import Foundation

/// `@unchecked Sendable`: the payload holds JSON values only, and nobody changes it.
public struct ShellHTTPEvent: @unchecked Sendable {
    public let id: UInt64
    public let type: String
    public let payload: [String: Any]
}

public final class ShellHTTPEventSubscription: @unchecked Sendable {
    private let cancelHandler: @Sendable () -> Void
    private var isCancelled = false
    private let lock = NSLock()

    fileprivate init(cancelHandler: @escaping @Sendable () -> Void) {
        self.cancelHandler = cancelHandler
    }

    public func cancel() {
        lock.lock()
        let shouldCancel = !isCancelled
        isCancelled = true
        lock.unlock()
        if shouldCancel {
            cancelHandler()
        }
    }

    deinit {
        cancel()
    }
}

public final class ShellHTTPEventHub: @unchecked Sendable {
    public typealias Handler = @Sendable (ShellHTTPEvent) -> Void

    private let lock = NSLock()
    private var nextEventID: UInt64 = 1
    private var nextSubscriberID: UInt64 = 1
    private var subscribers: [UInt64: Handler] = [:]

    public init() {}

    public func subscribe(_ handler: @escaping Handler) -> ShellHTTPEventSubscription {
        lock.lock()
        let subscriberID = nextSubscriberID
        nextSubscriberID += 1
        subscribers[subscriberID] = handler
        lock.unlock()

        return ShellHTTPEventSubscription { [weak self] in
            self?.unsubscribe(subscriberID)
        }
    }

    public func publish(type: String, payload: [String: Any] = [:]) {
        lock.lock()
        let event = ShellHTTPEvent(id: nextEventID, type: type, payload: payload)
        nextEventID += 1
        let handlers = Array(subscribers.values)
        lock.unlock()

        for handler in handlers {
            handler(event)
        }
    }

    private func unsubscribe(_ subscriberID: UInt64) {
        lock.lock()
        subscribers.removeValue(forKey: subscriberID)
        lock.unlock()
    }
}
