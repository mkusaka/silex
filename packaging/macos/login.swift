// ServiceManagement must identify Silex.app as the login item. Never
// register a detached copy or a helper that became the main executable.
import Darwin
import Foundation
import MachO
import ServiceManagement

private struct AppInfo: Decodable {
    let CFBundleIdentifier: String
    let CFBundleExecutable: String
    let CFBundlePackageType: String
}

private func regularFile(_ url: URL) -> Bool {
    url.resolvingSymlinksInPath().path == url.path &&
        (try? url.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true
}

private func inSilexBundle() -> Bool {
    let bundle = Bundle.main
    let app = bundle.bundleURL.resolvingSymlinksInPath()
    let plist = app.appendingPathComponent("Contents/Info.plist")
    let directory = app.appendingPathComponent("Contents/MacOS", isDirectory: true)
    let launcher = directory.appendingPathComponent("silex")
    let helper = directory.appendingPathComponent("silex-login")
    // CoreFoundation may report the running helper as executableURL.
    // Read the bundle's declared launch target independently of that cache.
    guard app.lastPathComponent == "Silex.app",
          bundle.bundleIdentifier == "io.github.mkusaka.silex",
          regularFile(plist), regularFile(launcher), regularFile(helper),
          let data = try? Data(contentsOf: plist),
          let info = try? PropertyListDecoder().decode(AppInfo.self, from: data),
          info.CFBundlePackageType == "APPL",
          info.CFBundleIdentifier == bundle.bundleIdentifier,
          info.CFBundleExecutable == "silex",
          FileManager.default.isExecutableFile(atPath: launcher.path),
          let executable = bundle.executableURL?.resolvingSymlinksInPath(),
          executable.path == launcher.path || executable.path == helper.path
    else { return false }

    // Use the image reported by dyld. The caller controls argv[0].
    var count = UInt32(PATH_MAX)
    var path = [CChar](repeating: 0, count: Int(count))
    guard _NSGetExecutablePath(&path, &count) == 0 else { return false }
    let image = URL(fileURLWithPath: String(cString: path)).resolvingSymlinksInPath()
    return image.path == helper.path
}

private func state(_ service: SMAppService) -> String {
    switch service.status {
    case .notRegistered: return "off"
    case .enabled: return "on"
    case .requiresApproval: return "approval"
    case .notFound: exit(1)
    @unknown default: exit(1)
    }
}

private enum Action: Equatable {
    case status, register, unregister
}

// Use the exact observed state to reject stale requests, including a change
// between the two different states that permit removal.
private func action(_ args: [String], observed: String) -> Action? {
    switch args {
    case ["status"]: return .status
    case ["enable", "off"] where observed == "off": return .register
    case ["disable", "on"] where observed == "on": return .unregister
    case ["disable", "approval"] where observed == "approval": return .unregister
    default: return nil
    }
}

private func checkActions() -> Bool {
    let invalid: [[String]] = [[], ["enable"], ["status", "on"], ["disable", "off"],
                               ["enable", "on"], ["enable", "off", "extra"]]
    for state in ["off", "on", "approval"] {
        guard action(["status"], observed: state) == .status,
              action(["enable", "off"], observed: state) == (state == "off" ? .register : nil),
              action(["disable", "on"], observed: state) == (state == "on" ? .unregister : nil),
              action(["disable", "approval"], observed: state) == (state == "approval" ? .unregister : nil)
        else { return false }
        for args in invalid {
            if action(args, observed: state) != nil { return false }
        }
    }
    return true
}

@main
struct Login {
    static func main() async {
        let args = Array(CommandLine.arguments.dropFirst())
        guard inSilexBundle() else { exit(1) }
        if args.first == "--check" {
            guard args.count == 1, checkActions() else { exit(1) }
            print("ok")
            return
        }
        // Register the enclosing application. The helper has no standalone
        // login item identifier or launch agent.
        let service = SMAppService.mainApp
        do {
            guard let requested = action(args, observed: state(service)) else { exit(1) }
            switch requested {
            case .status:
                break
            case .register:
                try service.register()
            case .unregister:
                try await service.unregister()
            }
            print(state(service))
        } catch {
            exit(1)
        }
    }
}
