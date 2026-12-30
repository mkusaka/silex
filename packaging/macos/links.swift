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

@MainActor
private final class Receiver: NSObject, NSApplicationDelegate {
    private var handled = false

    func application(_ application: NSApplication, open urls: [URL]) {
        guard !handled else { return }
        handled = true
        guard let args = arguments(for: urls), let target = launcher() else { exit(1) }
        let child = Process()
        child.executableURL = target
        child.arguments = args
        child.currentDirectoryURL = target.deletingLastPathComponent()
        child.standardInput = FileHandle.nullDevice
        child.standardOutput = FileHandle.nullDevice
        child.standardError = FileHandle.nullDevice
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
        guard launcher() != nil else { exit(1) }
        if CommandLine.arguments.dropFirst().first == "--check" {
            // Offline package smoke. Do not start AppKit or spawn a launcher.
            let url = URL(string: "silex://mode/emoji?q=c++")!
            guard arguments(for: [url]) == [url.absoluteString],
                  arguments(for: []) == nil, arguments(for: [url, url]) == nil,
                  arguments(for: [URL(string: "https://mode/emoji")!]) == nil,
                  arguments(for: [URL(string: "silex://mode/emoji?q=%0A")!]) == nil
            else { exit(1) }
            print("ok")
            return
        }
        let app = NSApplication.shared
        let receiver = Receiver()
        app.delegate = receiver
        withExtendedLifetime(receiver) { app.run() }
    }
}
