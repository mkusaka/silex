// Optional Launch Services receiver. Never interpret a link as command-line
// flags, a shell command, an executable path or a target application identifier.
import AppKit
import Darwin
import MachO

private func arguments(for urls: [URL]) -> [String]? {
    guard urls.count == 1, let url = urls.first else { return nil }
    let text = url.absoluteString
    guard text.utf8.count <= 4096, text.lowercased().hasPrefix("silex://"),
          url.fragment == nil, url.user == nil, url.password == nil, url.port == nil,
          let route = url.host?.lowercased(), ["search", "mode", "command"].contains(route),
          let decoded = text.removingPercentEncoding,
          decoded.rangeOfCharacter(from: .controlCharacters) == nil
    else { return nil }
    // The launcher's navigation parser remains authoritative for paths and fields.
    return [text]
}

private func launcher() -> URL? {
    let receiver = Bundle.main.bundleURL.resolvingSymlinksInPath()
    let helpers = receiver.deletingLastPathComponent()
    let contents = helpers.deletingLastPathComponent()
    let app = contents.deletingLastPathComponent()
    let target = contents.appendingPathComponent("MacOS/silex")
    var count = UInt32(PATH_MAX)
    var path = [CChar](repeating: 0, count: Int(count))
    guard _NSGetExecutablePath(&path, &count) == 0,
          URL(fileURLWithPath: String(cString: path)).resolvingSymlinksInPath().path ==
            receiver.appendingPathComponent("Contents/MacOS/silex-links").path,
          receiver.lastPathComponent == "Silex Links.app",
          Bundle.main.bundleIdentifier == "io.github.mkusaka.silex.links",
          helpers.lastPathComponent == "Helpers", contents.lastPathComponent == "Contents",
          app.pathExtension == "app", let parent = Bundle(url: app),
          parent.bundleIdentifier == "io.github.mkusaka.silex",
          parent.executableURL?.path == target.path,
          target.resolvingSymlinksInPath().path == target.path,
          (try? target.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true,
          FileManager.default.isExecutableFile(atPath: target.path)
    else { return nil }
    return target
}

// Build the same Process for production and smoke checks. Only the live
// Apple Event delegate calls run().
private func handoff(_ urls: [URL], to target: URL) -> Process? {
    guard let args = arguments(for: urls) else { return nil }
    let child = Process()
    child.executableURL = target
    child.arguments = args
    child.currentDirectoryURL = target.deletingLastPathComponent()
    child.standardInput = FileHandle.nullDevice
    child.standardOutput = FileHandle.nullDevice
    child.standardError = FileHandle.nullDevice
    return child
}

private func checkHandoff(_ target: URL) -> Bool {
    for input in ["silex://mode/emoji?q=c++", "silex://search?q=a%20b%26c",
                  "silex://mode/cam", "silex://search?q=--background"] {
        guard let url = URL(string: input), let child = handoff([url], to: target),
              child.executableURL?.path == target.path,
              child.currentDirectoryURL?.path == target.deletingLastPathComponent().path,
              child.arguments == [input], !child.isRunning,
              handoff([url, url], to: target) == nil else { return false }
    }
    for input in ["https://mode/emoji", "switchblade://mode/emoji", "silex://mode/emoji?q=%0A",
                  "silex://name@mode/emoji", "silex://mode:80/emoji", "silex://mode/emoji#x",
                  "silex://other/emoji", "silex://search?q=" + String(repeating: "a", count: 4096)] {
        guard let url = URL(string: input), handoff([url], to: target) == nil else { return false }
    }
    return handoff([], to: target) == nil
}

@MainActor
private final class Receiver: NSObject, NSApplicationDelegate {
    private var handled = false

    func application(_ application: NSApplication, open urls: [URL]) {
        guard !handled else { return }
        handled = true
        guard let target = launcher(), let child = handoff(urls, to: target) else { exit(1) }
        do { try child.run() } catch { exit(1) }
        DispatchQueue.main.async { NSApplication.shared.terminate(nil) }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        // Opening this bundle manually lets Launch Services discover it.
        // An ordinary launch has no URL to deliver and never starts Silex.
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
            NSApplication.shared.terminate(nil)
        }
    }
}

@main
struct Links {
    @MainActor static func main() {
        guard let target = launcher() else { exit(1) }
        let args = CommandLine.arguments.dropFirst()
        if args.first == "--check" {
            // Offline package smoke. Do not start AppKit or spawn a launcher.
            guard args.count == 1, checkHandoff(target) else { exit(1) }
            print("ok")
            return
        }
        let app = NSApplication.shared
        let receiver = Receiver()
        app.delegate = receiver
        withExtendedLifetime(receiver) { app.run() }
    }
}
