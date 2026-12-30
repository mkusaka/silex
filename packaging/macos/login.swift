// ServiceManagement must identify Silex.app as the login item. Never
// register a detached copy or a helper that became the main executable.
import Darwin
import Foundation
import MachO
import ServiceManagement

private func inSilexBundle() -> Bool {
    let bundle = Bundle.main
    let app = bundle.bundleURL.resolvingSymlinksInPath()
    let directory = app.appendingPathComponent("Contents/MacOS", isDirectory: true)
    let launcher = directory.appendingPathComponent("silex")
    let helper = directory.appendingPathComponent("silex-login")
    // argv[0] can be chosen by the caller; ask dyld for the running image.
    var count = UInt32(PATH_MAX)
    var path = [CChar](repeating: 0, count: Int(count))
    guard _NSGetExecutablePath(&path, &count) == 0,
          bundle.bundleIdentifier == "io.github.mkusaka.silex",
          app.lastPathComponent == "Silex.app",
          bundle.object(forInfoDictionaryKey: "CFBundleExecutable") as? String == "silex",
          let executable = bundle.executableURL,
          executable.lastPathComponent == "silex",
          executable.resolvingSymlinksInPath().path == launcher.path,
          FileManager.default.isExecutableFile(atPath: launcher.path),
          (try? launcher.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true
    else { return false }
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

@main
struct Login {
    static func main() async {
        let args = Array(CommandLine.arguments.dropFirst())
        guard inSilexBundle() else { exit(1) }
        let service = SMAppService.mainApp
        do {
            switch args {
            case ["status"]:
                break
            case ["enable", "off"]:
                guard state(service) == "off" else { exit(1) }
                try service.register()
            case ["disable", "on"], ["disable", "approval"]:
                guard state(service) == args[1] else { exit(1) }
                try await service.unregister()
            default:
                exit(1)
            }
            print(state(service))
        } catch {
            exit(1)
        }
    }
}
