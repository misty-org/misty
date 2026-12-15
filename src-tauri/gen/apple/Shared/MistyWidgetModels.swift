import Foundation

#if canImport(ActivityKit)
import ActivityKit
#endif

public let mistyAppGroupId = "group.com.mistysys.mobile"

public enum MistyWidgetRowState: String, Codable, Hashable {
    case working
    case waiting
    case results
}

public struct MistyWidgetRow: Codable, Hashable, Identifiable {
    public let agent: String
    public let mark: String
    public let state: MistyWidgetRowState
    public let doing: String
    public let title: String
    public let route: String
    public let at: Int64

    public var id: String {
        "\(agent)-\(route)-\(at)"
    }

    public init(
        agent: String,
        mark: String,
        state: MistyWidgetRowState,
        doing: String,
        title: String,
        route: String,
        at: Int64
    ) {
        self.agent = agent
        self.mark = mark
        self.state = state
        self.doing = doing
        self.title = title
        self.route = route
        self.at = at
    }
}

public struct MistyWidgetSnapshot: Codable, Hashable {
    public let v: Int
    public let at: Int64
    public let rows: [MistyWidgetRow]

    public init(v: Int, at: Int64, rows: [MistyWidgetRow]) {
        self.v = v
        self.at = at
        self.rows = rows
    }
}

public enum MistyWidgetStore {
    public static func containerURL() -> URL? {
        FileManager.default.containerURL(
            forSecurityApplicationGroupIdentifier: mistyAppGroupId
        )
    }

    public static func write(filename: String, json: String) {
        guard let data = json.data(using: .utf8),
              let container = containerURL()
        else {
            return
        }
        let target = container.appendingPathComponent(filename)
        try? data.write(to: target, options: .atomic)
    }

    public static func loadSnapshot() -> MistyWidgetSnapshot? {
        guard let container = containerURL() else { return nil }
        let target = container.appendingPathComponent("widget-snapshot.json")
        guard let data = try? Data(contentsOf: target) else { return nil }
        return try? JSONDecoder().decode(MistyWidgetSnapshot.self, from: data)
    }
}

public enum MistyDeepLink {
    public static func url(forRoute route: String) -> URL {
        let trimmed = route.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.hasPrefix("misty://"), let url = URL(string: trimmed) {
            return url
        }
        let stripped = trimmed.hasPrefix("/") ? String(trimmed.dropFirst()) : trimmed
        if !stripped.isEmpty, let url = URL(string: "misty://\(stripped)") {
            return url
        }
        return URL(string: "misty://home")!
    }

    public static func url(spaceId: String, channelId: String, threadId: String) -> URL {
        let c = channelId.isEmpty ? "everyone" : channelId
        if !spaceId.isEmpty && !threadId.isEmpty,
           let url = URL(string: "misty://space/\(spaceId)/c/\(c)/t/\(threadId)") {
            return url
        }
        return URL(string: "misty://home")!
    }
}

#if canImport(ActivityKit)
@available(iOS 16.1, *)
public struct MistyTurnActivityAttributes: ActivityAttributes {
    public struct ContentState: Codable, Hashable {
        public var state: String
        public var doing: String
        public var startedAt: Int64

        public init(state: String, doing: String, startedAt: Int64) {
            self.state = state
            self.doing = doing
            self.startedAt = startedAt
        }
    }

    public var agent: String
    public var thread: String
    public var threadId: String
    public var spaceId: String
    public var channelId: String
    public var mark: String

    public init(
        agent: String,
        thread: String,
        threadId: String,
        spaceId: String,
        channelId: String,
        mark: String
    ) {
        self.agent = agent
        self.thread = thread
        self.threadId = threadId
        self.spaceId = spaceId
        self.channelId = channelId
        self.mark = mark
    }
}
#endif
