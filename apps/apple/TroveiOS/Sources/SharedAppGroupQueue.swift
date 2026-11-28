import Foundation
import TroveKit

/// Shared App Group (`group.co.velofy.trove`) capture queue bridging `TroveShareExtension`,
/// Siri `AppIntents`, and the main `TroveiOS` app.
public struct QueuedCaptureItem: Codable, Sendable, Equatable, Identifiable {
    public let id: String
    public var title: String
    public var content: String
    public var urlString: String?
    public var memoryClass: MemoryClass
    public var tags: [String]
    public var capturedAt: Date

    public init(
        id: String = UUID().uuidString.lowercased(),
        title: String,
        content: String,
        urlString: String? = nil,
        memoryClass: MemoryClass = .reference,
        tags: [String] = ["shared"],
        capturedAt: Date = Date()
    ) {
        self.id = id
        self.title = title
        self.content = content
        self.urlString = urlString
        self.memoryClass = memoryClass
        self.tags = tags
        self.capturedAt = capturedAt
    }
}

public enum TroveAppGroupStore {
    public static let groupIdentifier = "group.co.velofy.trove"

    public static func containerURL() -> URL {
        if let shared = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: groupIdentifier) {
            return shared
        }
        return FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
    }

    public static func storeFileURL() -> URL {
        containerURL().appendingPathComponent("trove-ios-store.json")
    }

    public static func queueFileURL() -> URL {
        containerURL().appendingPathComponent("pending-share-captures.json")
    }

    public static func enqueue(_ item: QueuedCaptureItem) throws {
        let url = queueFileURL()
        var existing = readQueue()
        existing.append(item)
        let data = try TroveJSON.makeEncoder().encode(existing)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try data.write(to: url, options: .atomic)
    }

    public static func readQueue() -> [QueuedCaptureItem] {
        let url = queueFileURL()
        guard let data = try? Data(contentsOf: url),
              let items = try? TroveJSON.makeDecoder().decode([QueuedCaptureItem].self, from: data) else {
            return []
        }
        return items
    }

    public static func drainQueue() -> [QueuedCaptureItem] {
        let items = readQueue()
        if !items.isEmpty {
            try? FileManager.default.removeItem(at: queueFileURL())
        }
        return items
    }
}
