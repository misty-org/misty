import Foundation
import UserNotifications

@_silgen_name("misty_ios_activity_token")
private func misty_ios_activity_token(_ thread: UnsafePointer<CChar>, _ token: UnsafePointer<CChar>)

#if canImport(ActivityKit)
import ActivityKit
#endif

#if canImport(WidgetKit)
import WidgetKit
#endif

private struct NativeActivityAttributesPayload: Decodable {
    let agent: String
    let thread: String
    let threadId: String
    let spaceId: String
    let channelId: String
    let mark: String
}

private struct NativeActivityContentPayload: Decodable {
    let state: String
    let doing: String
    let startedAt: Int64
}

private struct NativeActivityEntryPayload: Decodable {
    let attributes: NativeActivityAttributesPayload
    let content: NativeActivityContentPayload
}

private struct NativeActivitySnapshotPayload: Decodable {
    let v: Int
    let activities: [NativeActivityEntryPayload]
}

/// Bridges Rust widget & Live Activity JSON snapshots into the iOS App Group,
/// WidgetKit timeline reloader, and ActivityKit Live Activities.
@objc(MistyNativeBridges)
public final class MistyNativeBridges: NSObject {
    @objc(publishWidgetJson:)
    public static func publishWidgetJson(_ json: NSString) {
        let text = json as String
        MistyWidgetStore.write(filename: "widget-snapshot.json", json: text)
        #if canImport(WidgetKit)
        WidgetCenter.shared.reloadAllTimelines()
        #endif
    }

    #if canImport(ActivityKit)
    @available(iOS 16.1, *)
    private static func observePush(_ activity: Activity<MistyTurnActivityAttributes>) {
        Task {
            for await token in activity.pushTokenUpdates {
                if Task.isCancelled { return }
                let hex = token.map { String(format: "%02x", $0) }.joined()
                activity.attributes.threadId.withCString { thread in
                    hex.withCString { value in misty_ios_activity_token(thread, value) }
                }
            }
        }
    }

    // The native store sends one complete snapshot per changed row. Serialize
    // them so parallel Activity.request calls cannot duplicate a thread.
    @MainActor private static var applying: Task<Void, Never>?
    #endif

    @objc(syncActivitiesJson:)
    public static func syncActivitiesJson(_ json: NSString) {
        let text = json as String
        MistyWidgetStore.write(filename: "live-activities.json", json: text)

        #if canImport(ActivityKit)
        if #available(iOS 16.1, *) {
            guard ActivityAuthorizationInfo().areActivitiesEnabled,
                  let data = text.data(using: .utf8),
                  let snapshot = try? JSONDecoder().decode(NativeActivitySnapshotPayload.self, from: data)
            else {
                return
            }

            let desiredByThread = Dictionary(
                snapshot.activities.map { ($0.attributes.threadId, $0) },
                uniquingKeysWith: { _, latest in latest }
            )

            DispatchQueue.main.async {
                let previous = applying
                applying = Task { @MainActor in
                    await previous?.value
                    let permission = await UNUserNotificationCenter.current().notificationSettings()
                    let pushType: PushType? = [.authorized, .provisional, .ephemeral].contains(permission.authorizationStatus) ? .token : nil
                    let existing = Activity<MistyTurnActivityAttributes>.activities
                    var seen = Set<String>()

                    for activity in existing {
                        let threadId = activity.attributes.threadId
                        if let entry = desiredByThread[threadId] {
                            seen.insert(threadId)
                            let nextState = MistyTurnActivityAttributes.ContentState(
                                state: entry.content.state,
                                doing: entry.content.doing,
                                startedAt: entry.content.startedAt
                            )
                            if #available(iOS 16.2, *) {
                                await activity.update(ActivityContent(state: nextState, staleDate: nil))
                            } else {
                                await activity.update(using: nextState)
                            }
                        } else {
                            let doneState = MistyTurnActivityAttributes.ContentState(
                                state: "finished",
                                doing: "Done",
                                startedAt: Int64(Date().timeIntervalSince1970 * 1000)
                            )
                            if #available(iOS 16.2, *) {
                                await activity.end(
                                    ActivityContent(state: doneState, staleDate: nil),
                                    dismissalPolicy: .after(Date().addingTimeInterval(5))
                                )
                            } else {
                                await activity.end(using: doneState, dismissalPolicy: .immediate)
                            }
                        }
                    }

                    for entry in snapshot.activities where !seen.contains(entry.attributes.threadId) {
                        let attributes = MistyTurnActivityAttributes(
                            agent: entry.attributes.agent,
                            thread: entry.attributes.thread,
                            threadId: entry.attributes.threadId,
                            spaceId: entry.attributes.spaceId,
                            channelId: entry.attributes.channelId,
                            mark: entry.attributes.mark
                        )
                        let state = MistyTurnActivityAttributes.ContentState(
                            state: entry.content.state,
                            doing: entry.content.doing,
                            startedAt: entry.content.startedAt
                        )
                        let activity: Activity<MistyTurnActivityAttributes>?
                        if #available(iOS 16.2, *) {
                            activity = try? Activity<MistyTurnActivityAttributes>.request(
                                attributes: attributes,
                                content: ActivityContent(state: state, staleDate: nil),
                                pushType: pushType
                            )
                        } else {
                            activity = try? Activity<MistyTurnActivityAttributes>.request(
                                attributes: attributes,
                                contentState: state,
                                pushType: pushType
                            )
                        }
                        if let activity, pushType != nil { observePush(activity) }
                    }
                }
            }
        }
        #endif
    }
}
