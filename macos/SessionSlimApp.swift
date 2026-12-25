import SwiftUI
import AppKit

// MARK: - Extensible Provider Registry

enum AppTab: String, CaseIterable, Identifiable {
    case cc = "Claude Code"
    case agy = "Antigravity"
    case codex = "Codex"

    var id: String { rawValue }
    var isAvailable: Bool { self != .codex }
    var icon: String {
        switch self {
        case .cc: return "sun.max.fill"
        case .agy: return "triangle.fill"
        case .codex: return "cube.transparent"
        }
    }
    var tint: Color {
        switch self {
        case .cc: return Color(hex: 0xE86A33)
        case .agy: return Color(hex: 0x263B59)
        case .codex: return Color(hex: 0x6B7280)
        }
    }
}

enum ItemFilter: String, CaseIterable, Identifiable {
    case all = "全部"
    case errors = "报错"
    case noise = "噪音"
    var id: String { rawValue }
}

// MARK: - v3 Warm Editorial Stationery Palette

extension Color {
    init(hex: UInt32, opacity: Double = 1.0) {
        self.init(
            .sRGB,
            red: Double((hex >> 16) & 0xFF) / 255.0,
            green: Double((hex >> 8) & 0xFF) / 255.0,
            blue: Double(hex & 0xFF) / 255.0,
            opacity: opacity
        )
    }
}

enum UI {
    static let canvas = Color(hex: 0xFAF8F4)       // Warm cream paper
    static let sidebar = Color(hex: 0xF4F1EA)      // Slightly deeper warm linen
    static let card = Color.white
    static let codeBg = Color(hex: 0xF6F4EF)
    static let outline = Color(hex: 0xDFD9CE)      // Soft warm stroke
    static let outlineStrong = Color(hex: 0xC9C1B3)
    static let divider = Color(hex: 0xEAE4D9)

    static let ink = Color(hex: 0x23211E)          // Warm charcoal ink
    static let inkSub = Color(hex: 0x666056)
    static let inkMuted = Color(hex: 0x999184)

    static let cobalt = Color(hex: 0x355EFF)
    static let cobaltSoft = Color(hex: 0xE7ECFF)
    static let coral = Color(hex: 0xFF5A4E)
    static let coralSoft = Color(hex: 0xFFE8E5)
    static let coralBorder = Color(hex: 0xFFBAB5)
    static let butter = Color(hex: 0xFFD95A)
    static let butterSoft = Color(hex: 0xFFF4C8)
    static let mint = Color(hex: 0x16B877)
    static let mintSoft = Color(hex: 0xDCF8EC)
    static let mintBorder = Color(hex: 0x9CE7C7)
    static let lavender = Color(hex: 0xE8E2FF)
    static let lavenderInk = Color(hex: 0x523DC9)
    static let lavenderBorder = Color(hex: 0xCFC3FF)

    static let folderPalette: [Color] = [
        Color(hex: 0x5B9DFF), // Sky blue
        Color(hex: 0xFFC23D), // Butter gold
        Color(hex: 0xA88BFF), // Soft violet
        Color(hex: 0x34C78D), // Mint green
        Color(hex: 0xFF8A6B), // Peach coral
    ]

    static func folderColor(for name: String) -> Color {
        let sum = name.unicodeScalars.reduce(0) { $0 + Int($1.value) }
        return folderPalette[sum % folderPalette.count]
    }

    static func chipStyle(for typeName: String, isError: Bool) -> (bg: Color, fg: Color, icon: String) {
        if isError || typeName.contains("ERROR") || typeName.contains("refusal") {
            return (coralSoft, Color(hex: 0xD4382C), "exclamationmark.circle.fill")
        }
        let low = typeName.lowercased()
        if low.contains("user") {
            return (cobaltSoft, cobalt, "bubble.left.fill")
        }
        if low.contains("tool") {
            return (mintSoft, Color(hex: 0x0D8A58), "wrench.and.screwdriver.fill")
        }
        if low.contains("planner") || low.contains("assistant") {
            return (lavender, lavenderInk, "sparkles")
        }
        if low.contains("checkpoint") {
            return (butterSoft, Color(hex: 0x9E6F00), "bookmark.fill")
        }
        return (Color(hex: 0xEFECE6), inkSub, "doc.text.fill")
    }
}

// MARK: - Models

struct CcSession: Identifiable, Hashable {
    var id: String { path }
    let project: String
    let projectLabel: String
    let title: String
    let subtitle: String
    let sessionId: String
    let path: String
    let sizeBytes: Int64
    let lines: Int
    let busy: Bool
}

struct CcProject: Identifiable, Hashable {
    var id: String { dir }
    let dir: String
    let cwd: String
}

struct CcItem: Identifiable, Hashable {
    var id: String { uuid }
    let pos: Int
    let uuid: String
    let kind: String
    let bytes: Int64
    let isError: Bool
    let isRefusal: Bool
    let isThinkingOnly: Bool
    let hasImage: Bool
    let preview: String

    var isNoise: Bool {
        isThinkingOnly || hasImage || kind.hasPrefix("attachment") || kind == "local_cmd" || kind.hasPrefix("system:")
    }
}

struct AgySession: Identifiable, Hashable {
    let id: String
    let title: String
    let agentName: String
    let workspace: String
    let projectId: String
    let parentId: String
    let parentTitle: String
    let nestingDepth: Int
    let sizeBytes: Int64
    let steps: Int
    let errors: Int
    let turns: Int
    let scratchBytes: Int64
    let walActive: Bool

    var isSubagent: Bool { nestingDepth > 0 || !parentId.isEmpty }
    var displayTitle: String {
        if isSubagent {
            let tag = agentName.isEmpty ? "" : "[\(agentName)] "
            return "\(tag)子代理"
        }
        return title.isEmpty ? String(id.prefix(12)) : title
    }
}

struct AgyProject: Identifiable, Hashable {
    var id: String { projectId }
    let projectId: String
    let label: String
    let workspaceUri: String
}

struct AgyStep: Identifiable, Hashable {
    var id: String { String(idx) }
    let idx: Int
    let stepType: Int
    let typeName: String
    let bytes: Int64
    let isError: Bool
    let preview: String
}

struct DetailSection: Identifiable {
    let id = UUID()
    let label: String
    let text: String
    let isError: Bool
}

struct DetailViewData {
    let id: String
    let title: String
    let badgeText: String
    let isError: Bool
    let indexLabel: String
    let meta: String
    let sections: [DetailSection]
}

// MARK: - Rust JSON Bridge

enum Backend {
    static let binPath: String = {
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        return "\(home)/.local/bin/session-slim"
    }()

    static func call(_ action: String, payload: [String: Any]? = nil) async throws -> [String: Any] {
        try await Task.detached(priority: .userInitiated) {
            let proc = Process()
            proc.executableURL = URL(fileURLWithPath: binPath)
            proc.arguments = ["json", action]

            let stdinPipe = Pipe()
            let stdoutPipe = Pipe()
            let stderrPipe = Pipe()
            proc.standardInput = stdinPipe
            proc.standardOutput = stdoutPipe
            proc.standardError = stderrPipe

            try proc.run()
            if let payload = payload {
                let data = try JSONSerialization.data(withJSONObject: payload)
                stdinPipe.fileHandleForWriting.write(data)
            }
            stdinPipe.fileHandleForWriting.closeFile()

            let outData = stdoutPipe.fileHandleForReading.readDataToEndOfFile()
            let errData = stderrPipe.fileHandleForReading.readDataToEndOfFile()
            proc.waitUntilExit()

            guard let obj = try JSONSerialization.jsonObject(with: outData) as? [String: Any] else {
                let errText = String(data: errData, encoding: .utf8) ?? "解析响应失败"
                throw NSError(domain: "SessionSlim", code: 1, userInfo: [NSLocalizedDescriptionKey: errText])
            }
            if (obj["ok"] as? Bool) == false {
                let msg = (obj["error"] as? String) ?? "操作失败"
                throw NSError(domain: "SessionSlim", code: 2, userInfo: [NSLocalizedDescriptionKey: msg])
            }
            return obj
        }.value
    }
}

// MARK: - Store

@MainActor
final class Store: ObservableObject {
    @Published var tab: AppTab = .agy
    @Published var searchText: String = ""
    @Published var itemFilter: ItemFilter = .all
    @Published var forceMode: Bool = false
    @Published var isBusy: Bool = false
    @Published var statusText: String = "准备就绪"
    @Published var statusIsError: Bool = false

    // Claude Code
    @Published var ccSessions: [CcSession] = []
    @Published var ccProjects: [CcProject] = []
    @Published var selectedCcPath: String?
    @Published var ccItems: [CcItem] = []
    @Published var ccTotalLines: Int = 0
    @Published var ccActiveCount: Int = 0
    @Published var ccSizeBytes: Int64 = 0
    @Published var ccActiveTokens: Int64 = 0
    @Published var ccKeepThinking: Bool = false
    @Published var ccKeepImages: Bool = false

    // Antigravity
    @Published var agySessions: [AgySession] = []
    @Published var agyProjects: [AgyProject] = []
    @Published var selectedAgyId: String?
    @Published var agySteps: [AgyStep] = []
    @Published var agyTotalSteps: Int = 0
    @Published var agyTotalErrors: Int = 0
    @Published var agyTurnsCount: Int = 0
    @Published var agySizeBytes: Int64 = 0
    @Published var agyOnlyErrors: Bool = false

    // Shared
    @Published var selectedIds: Set<String> = []
    @Published var detail: DetailViewData?
    @Published var expandedGroups: Set<String> = []
    @Published var confirmDeletePrompt: String?
    @Published var showQuitAgyAlert: Bool = false
    @Published var liveSyncOn: Bool = false
    @Published var linkedCcPaths: Set<String> = []
    @Published var linkedAgyIds: Set<String> = []
    private var watchProc: Process?
    private var pendingAgyAction: (() async -> Void)?
    private var relaunchAgyAfterAction: Bool = false

    func toggleLiveSync() {
        if liveSyncOn {
            watchProc?.terminate()
            watchProc = nil
            liveSyncOn = false
            setStatus("已关闭实时同步")
        } else {
            let p = Process()
            p.executableURL = URL(fileURLWithPath: Backend.binPath)
            p.arguments = ["watch", "--interval-ms", "1500"]
            p.standardOutput = Pipe()
            p.standardError = Pipe()
            do {
                try p.run()
                watchProc = p
                liveSyncOn = true
                setStatus("实时同步已开启（每 1.5s 检查 CC ↔ AGY 变更）")
            } catch {
                setStatus("启动实时同步失败: \(error.localizedDescription)", error: true)
            }
        }
    }

    var selectedAgySession: AgySession? { agySessions.first { $0.id == selectedAgyId } }
    var selectedCcSession: CcSession? { ccSessions.first { $0.path == selectedCcPath } }
    var ccErrorCount: Int { ccItems.filter { $0.isError || $0.isRefusal }.count }
    var ccNoiseCount: Int { ccItems.filter { $0.isNoise }.count }

    var filteredCcItems: [CcItem] {
        let q = searchText.trimmingCharacters(in: .whitespaces).lowercased()
        return ccItems.filter { it in
            switch itemFilter {
            case .all: break
            case .errors: if !(it.isError || it.isRefusal) { return false }
            case .noise: if !it.isNoise { return false }
            }
            if !q.isEmpty && !it.preview.lowercased().contains(q) && !it.kind.lowercased().contains(q) {
                return false
            }
            return true
        }
    }

    var filteredAgySteps: [AgyStep] {
        let q = searchText.trimmingCharacters(in: .whitespaces).lowercased()
        return agySteps.filter { st in
            if !q.isEmpty && !st.preview.lowercased().contains(q) && !st.typeName.lowercased().contains(q) && !String(st.idx).contains(q) {
                return false
            }
            return true
        }
    }

    func setStatus(_ msg: String, error: Bool = false) {
        statusText = msg
        statusIsError = error
    }

    func loadAll() async {
        await loadCcSessions()
        await loadAgySessions()
        await loadSyncLinks()
        if tab == .agy && selectedAgyId == nil, let first = agySessions.first {
            await selectAgy(first.id)
        } else if tab == .cc && selectedCcPath == nil, let first = ccSessions.first {
            await selectCc(first.path)
        }
    }

    func loadSyncLinks() async {
        do {
            let r = try await Backend.call("sync-links")
            var ccSet = Set<String>()
            var agySet = Set<String>()
            if let arr = r["links"] as? [[String: Any]] {
                for l in arr {
                    if let cp = l["cc_path"] as? String { ccSet.insert(cp) }
                    if let ai = l["agy_id"] as? String { agySet.insert(ai) }
                }
            }
            linkedCcPaths = ccSet
            linkedAgyIds = agySet
        } catch {}
    }

    func unlinkCurrent() async {
        let payload: [String: Any]
        if tab == .cc, let p = selectedCcPath {
            payload = ["cc_path": p]
        } else if tab == .agy, let id = selectedAgyId {
            payload = ["agy_id": id]
        } else {
            return
        }
        do {
            _ = try await Backend.call("sync-unlink", payload: payload)
            await loadSyncLinks()
            setStatus("已解除同步绑定（两侧会话文件已保留）")
        } catch {
            setStatus("解绑失败: \(error.localizedDescription)", error: true)
        }
    }

    func loadCcSessions() async {
        do {
            async let sRes = Backend.call("cc-sessions")
            async let pRes = Backend.call("cc-projects")
            let (sj, pj) = try await (sRes, pRes)
            if let arr = sj["sessions"] as? [[String: Any]] {
                ccSessions = arr.map {
                    CcSession(
                        project: $0["project"] as? String ?? "",
                        projectLabel: $0["project_label"] as? String ?? "",
                        title: $0["title"] as? String ?? "",
                        subtitle: $0["subtitle"] as? String ?? "",
                        sessionId: $0["id"] as? String ?? "",
                        path: $0["path"] as? String ?? "",
                        sizeBytes: ($0["size_bytes"] as? NSNumber)?.int64Value ?? 0,
                        lines: ($0["lines"] as? NSNumber)?.intValue ?? 0,
                        busy: $0["busy"] as? Bool ?? false
                    )
                }
                for s in ccSessions { expandedGroups.insert("cc:\(s.projectLabel)") }
            }
            if let arr = pj["projects"] as? [[String: Any]] {
                ccProjects = arr.map { CcProject(dir: $0["dir"] as? String ?? "", cwd: $0["cwd"] as? String ?? "") }
            }
        } catch {
            setStatus("加载 Claude Code 失败: \(error.localizedDescription)", error: true)
        }
    }

    func loadAgySessions() async {
        do {
            async let sRes = Backend.call("agy-sessions")
            async let pRes = Backend.call("agy-projects")
            let (sj, pj) = try await (sRes, pRes)
            if let arr = sj["sessions"] as? [[String: Any]] {
                agySessions = arr.map {
                    AgySession(
                        id: $0["id"] as? String ?? "",
                        title: $0["title"] as? String ?? "",
                        agentName: $0["agent_name"] as? String ?? "",
                        workspace: $0["workspace"] as? String ?? "",
                        projectId: $0["project_id"] as? String ?? "",
                        parentId: $0["parent_id"] as? String ?? "",
                        parentTitle: $0["parent_title"] as? String ?? "",
                        nestingDepth: ($0["nesting_depth"] as? NSNumber)?.intValue ?? 0,
                        sizeBytes: ($0["size_bytes"] as? NSNumber)?.int64Value ?? 0,
                        steps: ($0["steps"] as? NSNumber)?.intValue ?? 0,
                        errors: ($0["errors"] as? NSNumber)?.intValue ?? 0,
                        turns: ($0["turns"] as? NSNumber)?.intValue ?? 0,
                        scratchBytes: ($0["scratch_bytes"] as? NSNumber)?.int64Value ?? 0,
                        walActive: $0["wal_active"] as? Bool ?? false
                    )
                }
                for s in agySessions { expandedGroups.insert("agy:\(s.workspace.isEmpty ? "未分组" : s.workspace)") }
            }
            if let arr = pj["projects"] as? [[String: Any]] {
                agyProjects = arr.compactMap {
                    let pid = $0["project_id"] as? String ?? ""
                    if pid == "default-cli-project" { return nil }
                    return AgyProject(projectId: pid, label: $0["label"] as? String ?? "", workspaceUri: $0["workspace_uri"] as? String ?? "")
                }
            }
        } catch {
            setStatus("加载 Antigravity 失败: \(error.localizedDescription)", error: true)
        }
    }

    func selectCc(_ path: String) async {
        selectedCcPath = path
        selectedIds.removeAll()
        detail = nil
        isBusy = true
        defer { isBusy = false }
        do {
            let res = try await Backend.call("cc-messages", payload: ["path": path])
            if let data = res["data"] as? [String: Any] {
                ccTotalLines = (data["total_lines"] as? NSNumber)?.intValue ?? 0
                ccActiveCount = (data["active_count"] as? NSNumber)?.intValue ?? 0
                ccSizeBytes = (data["size_bytes"] as? NSNumber)?.int64Value ?? 0
                ccActiveTokens = (data["active_tokens"] as? NSNumber)?.int64Value ?? 0
                if let arr = data["items"] as? [[String: Any]] {
                    ccItems = arr.map {
                        CcItem(
                            pos: ($0["pos"] as? NSNumber)?.intValue ?? 0,
                            uuid: $0["uuid"] as? String ?? "",
                            kind: $0["kind"] as? String ?? "",
                            bytes: ($0["bytes"] as? NSNumber)?.int64Value ?? 0,
                            isError: $0["is_error"] as? Bool ?? false,
                            isRefusal: $0["is_refusal"] as? Bool ?? false,
                            isThinkingOnly: $0["is_thinking_only"] as? Bool ?? false,
                            hasImage: $0["has_image"] as? Bool ?? false,
                            preview: $0["preview"] as? String ?? ""
                        )
                    }
                }
                setStatus("已加载 \(ccItems.count) 条活跃消息")
            }
        } catch {
            setStatus("读取消息失败: \(error.localizedDescription)", error: true)
        }
    }

    func selectAgy(_ id: String, onlyErrors: Bool? = nil) async {
        selectedAgyId = id
        if let oe = onlyErrors { agyOnlyErrors = oe }
        selectedIds.removeAll()
        detail = nil
        isBusy = true
        defer { isBusy = false }
        do {
            let res = try await Backend.call("agy-steps", payload: ["id": id, "only_errors": agyOnlyErrors, "limit": 500])
            if let data = res["data"] as? [String: Any] {
                agySizeBytes = (data["size_bytes"] as? NSNumber)?.int64Value ?? 0
                agyTotalSteps = (data["total_steps"] as? NSNumber)?.intValue ?? 0
                agyTotalErrors = (data["total_errors"] as? NSNumber)?.intValue ?? 0
                agyTurnsCount = (data["turns"] as? [Any])?.count ?? 0
                if let arr = data["steps"] as? [[String: Any]] {
                    agySteps = arr.map {
                        AgyStep(
                            idx: ($0["idx"] as? NSNumber)?.intValue ?? 0,
                            stepType: ($0["step_type"] as? NSNumber)?.intValue ?? 0,
                            typeName: $0["type_name"] as? String ?? "",
                            bytes: ($0["bytes"] as? NSNumber)?.int64Value ?? 0,
                            isError: $0["is_error"] as? Bool ?? false,
                            preview: $0["preview"] as? String ?? ""
                        )
                    }
                }
                setStatus("已加载 \(agySteps.count) 个步骤")
            }
        } catch {
            setStatus("读取步骤失败: \(error.localizedDescription)", error: true)
        }
    }

    func openCcDetail(_ uuid: String) async {
        guard let path = selectedCcPath else { return }
        do {
            let res = try await Backend.call("cc-message", payload: ["path": path, "uuid": uuid])
            if let d = res["data"] as? [String: Any] {
                let t = d["type"] as? String ?? ""
                let st = d["subtype"] as? String ?? ""
                let badge = st.isEmpty ? t : "\(t):\(st)"
                let bytes = (d["bytes"] as? NSNumber)?.int64Value ?? 0
                let ts = String(((d["timestamp"] as? String) ?? "").replacingOccurrences(of: "T", with: " ").prefix(19))
                let secs = parseSections(d["sections"])
                let isErr = secs.contains { $0.isError }
                let pos = ccItems.first { $0.uuid == uuid }?.pos ?? 0
                detail = DetailViewData(id: uuid, title: badge, badgeText: badge, isError: isErr, indexLabel: "#\(pos)", meta: "\(fmtBytes(bytes))  ·  \(ts)", sections: secs)
            }
        } catch {
            setStatus("读取详情失败: \(error.localizedDescription)", error: true)
        }
    }

    func openAgyDetail(_ idx: Int) async {
        guard let id = selectedAgyId else { return }
        do {
            let res = try await Backend.call("agy-step", payload: ["id": id, "idx": idx])
            if let d = res["data"] as? [String: Any] {
                let name = d["type_name"] as? String ?? ""
                let bytes = (d["bytes"] as? NSNumber)?.int64Value ?? 0
                let status = (d["status"] as? NSNumber)?.intValue ?? 0
                let eid = ((d["meta"] as? [String: Any])?["execution_id"] as? String) ?? ""
                let secs = parseSections(d["sections"])
                let isErr = name == "ERROR_MSG" || secs.contains { $0.isError }
                detail = DetailViewData(id: String(idx), title: name, badgeText: name, isError: isErr, indexLabel: "#\(idx)", meta: "\(fmtBytes(bytes)) · Status \(status) · \(eid.prefix(8))", sections: secs)
            }
        } catch {
            setStatus("读取详情失败: \(error.localizedDescription)", error: true)
        }
    }

    func navigateDetail(delta: Int) async {
        guard let cur = detail?.id else { return }
        if tab == .cc {
            let list = filteredCcItems
            if let i = list.firstIndex(where: { $0.uuid == cur }) {
                let ni = i + delta
                if ni >= 0 && ni < list.count { await openCcDetail(list[ni].uuid) }
            }
        } else if tab == .agy {
            let list = filteredAgySteps
            if let i = list.firstIndex(where: { String($0.idx) == cur }) {
                let ni = i + delta
                if ni >= 0 && ni < list.count { await openAgyDetail(list[ni].idx) }
            }
        }
    }

    func parseSections(_ raw: Any?) -> [DetailSection] {
        guard let arr = raw as? [[String: Any]] else { return [] }
        return arr.map {
            DetailSection(label: $0["label"] as? String ?? "", text: $0["text"] as? String ?? "", isError: $0["is_error"] as? Bool ?? false)
        }
    }

    func guardAgyWrite(id: String, action: @escaping () async -> Void) async {
        if forceMode {
            await action()
            return
        }
        do {
            let st = try await Backend.call("agy-status", payload: ["id": id])
            let running = st["running"] as? Bool ?? false
            let wal = st["wal_active"] as? Bool ?? false
            if running || wal {
                pendingAgyAction = action
                showQuitAgyAlert = true
                return
            }
        } catch {}
        await action()
    }

    func confirmQuitAgyAndRun() async {
        guard let action = pendingAgyAction else { return }
        pendingAgyAction = nil
        showQuitAgyAlert = false
        isBusy = true
        setStatus("正在优雅关闭 Antigravity...")
        do {
            _ = try await Backend.call("agy-quit")
            relaunchAgyAfterAction = true
            isBusy = false
            await action()
            if relaunchAgyAfterAction {
                relaunchAgyAfterAction = false
                _ = try? await Backend.call("agy-relaunch")
                setStatus(statusText + " · 已自动重开 Antigravity")
            }
        } catch {
            isBusy = false
            relaunchAgyAfterAction = false
            setStatus("关闭 Antigravity 失败: \(error.localizedDescription)", error: true)
        }
    }

    func ccAutoClean(dryRun: Bool) async {
        guard let path = selectedCcPath else { return }
        isBusy = true
        defer { isBusy = false }
        do {
            let r = try await Backend.call("cc-clean", payload: [
                "path": path, "dry_run": dryRun,
                "keep_thinking": ccKeepThinking, "keep_images": ccKeepImages, "force": forceMode,
            ])
            let ob = (r["orig_bytes"] as? NSNumber)?.int64Value ?? 0
            let nb = (r["new_bytes"] as? NSNumber)?.int64Value ?? 0
            let ot = (r["orig_tokens"] as? NSNumber)?.int64Value ?? 0
            let nt = (r["new_tokens"] as? NSNumber)?.int64Value ?? 0
            let ol = (r["orig_lines"] as? NSNumber)?.intValue ?? 0
            let nl = (r["new_lines"] as? NSNumber)?.intValue ?? 0
            if dryRun {
                setStatus("预览：\(ol) → \(nl) 行 · Tokens ~\(ot) → ~\(nt)")
            } else {
                setStatus("瘦身成功！\(fmtBytes(ob)) → \(fmtBytes(nb)) · Tokens ~\(ot) → ~\(nt)")
                await loadCcSessions()
                await selectCc(path)
            }
        } catch {
            setStatus("优化失败: \(error.localizedDescription)", error: true)
        }
    }

    func agyAutoOptimize() async {
        guard let id = selectedAgyId else { return }
        await guardAgyWrite(id: id) { await self.performAgyAutoOptimize(id: id) }
    }

    private func performAgyAutoOptimize(id: String) async {
        isBusy = true
        defer { isBusy = false }
        do {
            let r = try await Backend.call("agy-auto-optimize", payload: ["id": id, "force": forceMode])
            let bs = (r["before_steps"] as? NSNumber)?.intValue ?? 0
            let as_ = (r["after_steps"] as? NSNumber)?.intValue ?? 0
            let bb = (r["before_bytes"] as? NSNumber)?.int64Value ?? 0
            let ab = (r["after_bytes"] as? NSNumber)?.int64Value ?? 0
            setStatus("已清除报错并重编索引：\(bs) → \(as_) 步 · \(fmtBytes(bb)) → \(fmtBytes(ab))")
            await loadAgySessions()
            await selectAgy(id)
        } catch {
            setStatus("清理失败: \(error.localizedDescription)", error: true)
        }
    }

    func agyRollback() async {
        guard let id = selectedAgyId else { return }
        await guardAgyWrite(id: id) { await self.performAgyRollback(id: id) }
    }

    private func performAgyRollback(id: String) async {
        isBusy = true
        defer { isBusy = false }
        do {
            let r = try await Backend.call("agy-rollback", payload: ["id": id, "drop_last_turns": 1, "force": forceMode])
            let bs = (r["before_steps"] as? NSNumber)?.intValue ?? 0
            let as_ = (r["after_steps"] as? NSNumber)?.intValue ?? 0
            setStatus("已回滚最后 1 轮：\(bs) → \(as_) 步")
            await loadAgySessions()
            await selectAgy(id)
        } catch {
            setStatus("回滚失败: \(error.localizedDescription)", error: true)
        }
    }

    func agyCleanScratch() async {
        guard let id = selectedAgyId else { return }
        isBusy = true
        defer { isBusy = false }
        do {
            let r = try await Backend.call("agy-clean-scratch", payload: ["id": id])
            let freed = (r["freed_bytes"] as? NSNumber)?.int64Value ?? 0
            setStatus("已释放 Scratch \(fmtBytes(freed))")
            await loadAgySessions()
        } catch {
            setStatus("清理 Scratch 失败: \(error.localizedDescription)", error: true)
        }
    }

    func deleteSelected() async {
        let ids = Array(selectedIds)
        guard !ids.isEmpty else { return }
        if tab == .agy, let id = selectedAgyId {
            await guardAgyWrite(id: id) { await self.performAgyDelete(id: id, ids: ids) }
            return
        }
        isBusy = true
        defer { isBusy = false }
        do {
            if tab == .cc, let path = selectedCcPath {
                let r = try await Backend.call("cc-delete", payload: ["path": path, "uuids": ids, "force": forceMode])
                let ob = (r["orig_bytes"] as? NSNumber)?.int64Value ?? 0
                let nb = (r["new_bytes"] as? NSNumber)?.int64Value ?? 0
                setStatus("已删除 \(ids.count) 条：\(fmtBytes(ob)) → \(fmtBytes(nb))")
                await loadCcSessions()
                await selectCc(path)
            }
        } catch {
            setStatus("删除失败: \(error.localizedDescription)", error: true)
        }
    }

    private func performAgyDelete(id: String, ids: [String]) async {
        isBusy = true
        defer { isBusy = false }
        do {
            let intIds = ids.compactMap { Int($0) }
            let r = try await Backend.call("agy-delete-steps", payload: ["id": id, "step_indices": intIds, "force": forceMode])
            let bs = (r["before_steps"] as? NSNumber)?.intValue ?? 0
            let as_ = (r["after_steps"] as? NSNumber)?.intValue ?? 0
            setStatus("已删除选中步骤：\(bs) → \(as_) 步")
            await loadAgySessions()
            await selectAgy(id)
        } catch {
            setStatus("删除失败: \(error.localizedDescription)", error: true)
        }
    }

    func moveCc(to proj: CcProject) async {
        guard let path = selectedCcPath else { return }
        isBusy = true
        defer { isBusy = false }
        do {
            let r = try await Backend.call("cc-move", payload: ["path": path, "target_dir": proj.dir, "target_cwd": proj.cwd, "force": forceMode])
            let np = (r["new_path"] as? String) ?? path
            setStatus("已移动到 \(proj.cwd)")
            await loadCcSessions()
            await selectCc(np)
        } catch {
            setStatus("移动失败: \(error.localizedDescription)", error: true)
        }
    }

    func syncCcToAgy() async {
        guard let path = selectedCcPath else { return }
        await guardAgyWrite(id: "") { await self.performSyncCcToAgy(path: path) }
    }

    private func performSyncCcToAgy(path: String) async {
        isBusy = true
        defer { isBusy = false }
        do {
            let r = try await Backend.call("sync-cc-to-agy", payload: ["path": path])
            let n = (r["synced_turns"] as? NSNumber)?.intValue ?? 0
            let title = (r["title"] as? String) ?? ""
            setStatus("已同步到 Antigravity：\(title)（\(n) 条对话）")
            await loadAgySessions()
            await loadSyncLinks()
        } catch {
            setStatus("同步失败: \(error.localizedDescription)", error: true)
        }
    }

    func syncAgyToCc() async {
        guard let id = selectedAgyId else { return }
        isBusy = true
        defer { isBusy = false }
        do {
            let r = try await Backend.call("sync-agy-to-cc", payload: ["id": id])
            let n = (r["synced_turns"] as? NSNumber)?.intValue ?? 0
            let title = (r["title"] as? String) ?? ""
            setStatus("已同步到 Claude Code：\(title)（\(n) 条对话）")
            await loadCcSessions()
            await loadSyncLinks()
        } catch {
            setStatus("同步失败: \(error.localizedDescription)", error: true)
        }
    }

    func moveAgy(to proj: AgyProject) async {
        guard let id = selectedAgyId else { return }
        await guardAgyWrite(id: id) { await self.performMoveAgy(id: id, to: proj) }
    }

    private func performMoveAgy(id: String, to proj: AgyProject) async {
        isBusy = true
        defer { isBusy = false }
        do {
            let r = try await Backend.call("agy-move", payload: ["id": id, "target_project_id": proj.projectId, "target_workspace_uri": proj.workspaceUri, "force": forceMode])
            let subCnt = (r["moved_subagents"] as? NSNumber)?.intValue ?? 0
            if subCnt > 0 {
                setStatus("已归属到 \(proj.label)（含 \(subCnt) 个子代理）")
            } else {
                setStatus("已归属到 \(proj.label)")
            }
            await loadAgySessions()
        } catch {
            setStatus("移动失败: \(error.localizedDescription)", error: true)
        }
    }
}

func fmtBytes(_ b: Int64) -> String {
    if b >= 1024 * 1024 { return String(format: "%.1f MB", Double(b) / 1048576.0) }
    if b >= 1024 { return String(format: "%.1f KB", Double(b) / 1024.0) }
    return "\(b) B"
}

func fmtShort(_ b: Int64) -> String {
    if b >= 1024 * 1024 { return String(format: "%.0fM", Double(b) / 1048576.0) }
    if b >= 1024 { return String(format: "%.0fK", Double(b) / 1024.0) }
    return "\(b)B"
}

// MARK: - Mascot Image Helper

enum Assets {
    static let logo: NSImage? = {
        if let url = Bundle.main.url(forResource: "logo", withExtension: "png"),
           let img = NSImage(contentsOf: url) {
            return img
        }
        return nil
    }()
}

struct MascotIcon: View {
    let size: CGFloat
    var body: some View {
        if let img = Assets.logo {
            Image(nsImage: img)
                .resizable()
                .aspectRatio(contentMode: .fit)
                .frame(width: size, height: size)
                .clipShape(RoundedRectangle(cornerRadius: size * 0.24, style: .continuous))
        } else {
            ZStack {
                RoundedRectangle(cornerRadius: size * 0.24, style: .continuous)
                    .fill(UI.cobalt)
                    .frame(width: size, height: size)
                Image(systemName: "sparkles")
                    .font(.system(size: size * 0.48, weight: .bold))
                    .foregroundStyle(.white)
            }
        }
    }
}

// MARK: - Reusable Tactile Components

struct TactileButton: View {
    let title: String
    let icon: String
    let bg: Color
    let fg: Color
    let border: Color
    var disabled: Bool = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 5) {
                Image(systemName: icon)
                    .font(.system(size: 11.5, weight: .semibold))
                Text(title)
                    .font(.system(size: 12, weight: .semibold))
                    .lineLimit(1)
            }
            .foregroundStyle(disabled ? UI.inkMuted : fg)
            .padding(.horizontal, 12)
            .padding(.vertical, 7)
            .background(disabled ? Color(hex: 0xEFECE6) : bg, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(disabled ? UI.outline : border, lineWidth: 1.2))
            .shadow(color: disabled ? .clear : Color.black.opacity(0.05), radius: 2, y: 1)
        }
        .buttonStyle(.plain)
        .disabled(disabled)
        .fixedSize()
    }
}

struct TypeChip: View {
    let text: String
    let isError: Bool

    var body: some View {
        let s = UI.chipStyle(for: text, isError: isError)
        HStack(spacing: 4) {
            Image(systemName: s.icon).font(.system(size: 9.5))
            Text(text).font(.system(size: 10.5, weight: .semibold)).lineLimit(1)
        }
        .padding(.horizontal, 7)
        .padding(.vertical, 3)
        .background(s.bg, in: Capsule())
        .foregroundStyle(s.fg)
    }
}

struct SoftCheck: View {
    let checked: Bool
    var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 5, style: .continuous)
                .fill(checked ? UI.cobalt : Color.white)
                .frame(width: 16, height: 16)
            RoundedRectangle(cornerRadius: 5, style: .continuous)
                .strokeBorder(checked ? UI.cobalt : UI.outlineStrong, lineWidth: 1.3)
                .frame(width: 16, height: 16)
            if checked {
                Image(systemName: "checkmark")
                    .font(.system(size: 9, weight: .bold))
                    .foregroundStyle(.white)
            }
        }
    }
}

struct SlimMeterBar: View {
    let cleanBytes: Int64
    let errorBytes: Int64
    let noiseBytes: Int64
    let scratchBytes: Int64

    var body: some View {
        let total = max(Int64(1), cleanBytes + errorBytes + noiseBytes + scratchBytes)
        let cRatio = Double(cleanBytes) / Double(total)
        let eRatio = Double(errorBytes) / Double(total)
        let nRatio = Double(noiseBytes) / Double(total)
        let sRatio = Double(scratchBytes) / Double(total)

        VStack(alignment: .leading, spacing: 6) {
            GeometryReader { geo in
                let w = max(1, geo.size.width)
                HStack(spacing: 2) {
                    if cRatio > 0.01 {
                        RoundedRectangle(cornerRadius: 4).fill(UI.mint).frame(width: max(6, w * cRatio - 1))
                    }
                    if eRatio > 0.005 {
                        RoundedRectangle(cornerRadius: 4).fill(UI.coral).frame(width: max(6, w * eRatio - 1))
                    }
                    if nRatio > 0.005 {
                        RoundedRectangle(cornerRadius: 4).fill(UI.butter).frame(width: max(6, w * nRatio - 1))
                    }
                    if sRatio > 0.005 {
                        RoundedRectangle(cornerRadius: 4).fill(UI.lavenderBorder).frame(width: max(6, w * sRatio - 1))
                    }
                }
            }
            .frame(height: 16)
            .padding(3)
            .background(Color(hex: 0xEFECE6), in: RoundedRectangle(cornerRadius: 7, style: .continuous))

            HStack(spacing: 14) {
                legend(UI.mint, "干净上下文", fmtBytes(cleanBytes))
                legend(UI.coral, "报错", fmtBytes(errorBytes))
                if noiseBytes > 0 { legend(UI.butter, "噪音", fmtBytes(noiseBytes)) }
                if scratchBytes > 0 { legend(UI.lavenderInk.opacity(0.65), "临时 Scratch", fmtBytes(scratchBytes)) }
            }
        }
    }

    func legend(_ color: Color, _ name: String, _ val: String) -> some View {
        HStack(spacing: 5) {
            RoundedRectangle(cornerRadius: 3).fill(color).frame(width: 9, height: 9)
            Text("\(name): \(val)").font(.system(size: 11, weight: .medium)).foregroundStyle(UI.inkSub)
        }
    }
}

// MARK: - Top Bar

struct TopBar: View {
    @ObservedObject var store: Store

    var body: some View {
        HStack(spacing: 12) {
            MascotIcon(size: 30)
            Text("SessionSlim")
                .font(.system(size: 16, weight: .heavy, design: .rounded))
                .foregroundStyle(UI.ink)
            Text("AI 会话瘦身 · 优化 · 跨智能体同步工作室")
                .font(.system(size: 11.5))
                .foregroundStyle(UI.inkMuted)
                .lineLimit(1)

            Spacer()

            // Search box
            HStack(spacing: 6) {
                Image(systemName: "magnifyingglass").font(.system(size: 11.5)).foregroundStyle(UI.inkMuted)
                TextField("搜索会话 / 内容 / 报错...", text: $store.searchText)
                    .textFieldStyle(.plain)
                    .font(.system(size: 12))
                    .foregroundStyle(UI.ink)
                if !store.searchText.isEmpty {
                    Button { store.searchText = "" } label: {
                        Image(systemName: "xmark.circle.fill").font(.system(size: 11.5)).foregroundStyle(UI.inkMuted)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 5.5)
            .frame(width: 210)
            .background(Color.white, in: Capsule())
            .overlay(Capsule().strokeBorder(UI.outline, lineWidth: 1.2))

            Button {
                store.toggleLiveSync()
            } label: {
                HStack(spacing: 5) {
                    Circle()
                        .fill(store.liveSyncOn ? UI.mint : UI.inkMuted.opacity(0.6))
                        .frame(width: 7, height: 7)
                    Text(store.liveSyncOn ? "实时同步中" : "实时同步")
                        .font(.system(size: 11, weight: .semibold))
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 5.5)
                .background(store.liveSyncOn ? UI.mintSoft : Color.white, in: Capsule())
                .foregroundStyle(store.liveSyncOn ? Color(hex: 0x0D8A58) : UI.inkSub)
                .overlay(Capsule().strokeBorder(store.liveSyncOn ? UI.mintBorder : UI.outline, lineWidth: 1.2))
            }
            .buttonStyle(.plain)
            .help("后台每 1.5 秒自动增量同步已绑定的 CC ↔ AGY 会话")

            Button {
                store.forceMode.toggle()
            } label: {
                HStack(spacing: 4) {
                    Image(systemName: store.forceMode ? "lock.open.fill" : "lock.fill").font(.system(size: 10.5))
                    Text(store.forceMode ? "强制中" : "安全锁").font(.system(size: 11, weight: .semibold))
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 5.5)
                .background(store.forceMode ? UI.butterSoft : UI.mintSoft, in: Capsule())
                .foregroundStyle(store.forceMode ? Color(hex: 0x9E6F00) : Color(hex: 0x0D8A58))
                .overlay(Capsule().strokeBorder(store.forceMode ? UI.butter : UI.mintBorder, lineWidth: 1))
            }
            .buttonStyle(.plain)
            .help("开启时跳过自动关闭 Antigravity 检测")

            Button {
                Task {
                    await store.loadAll()
                    store.setStatus("已刷新")
                }
            } label: {
                Image(systemName: "arrow.clockwise")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(UI.inkSub)
                    .frame(width: 28, height: 28)
                    .background(Color.white, in: Circle())
                    .overlay(Circle().strokeBorder(UI.outline, lineWidth: 1.2))
            }
            .buttonStyle(.plain)
            .help("刷新全部会话")
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 9)
        .background(UI.canvas)
        .overlay(alignment: .bottom) { Rectangle().fill(UI.divider).frame(height: 1) }
    }
}

// MARK: - Left Sidebar (Folders + Subagents)

struct SidebarView: View {
    @ObservedObject var store: Store

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("智能体 / 提供商")
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundStyle(UI.inkMuted)
                .padding(.horizontal, 14)
                .padding(.top, 12)
                .padding(.bottom, 6)

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(AppTab.allCases) { t in
                        let active = store.tab == t
                        Button {
                            if !t.isAvailable {
                                store.setStatus("\(t.rawValue) 适配器预留中，后续可直接接入")
                                return
                            }
                            if store.tab != t {
                                store.tab = t
                                store.selectedIds.removeAll()
                                store.detail = nil
                                store.itemFilter = .all
                                Task {
                                    if t == .cc && store.selectedCcPath == nil, let f = store.ccSessions.first {
                                        await store.selectCc(f.path)
                                    } else if t == .agy && store.selectedAgyId == nil, let f = store.agySessions.first {
                                        await store.selectAgy(f.id)
                                    }
                                }
                            }
                        } label: {
                            HStack(spacing: 5) {
                                Image(systemName: t.icon)
                                    .font(.system(size: 10.5, weight: .semibold))
                                    .foregroundStyle(active ? t.tint : UI.inkMuted)
                                Text(t.rawValue)
                                    .font(.system(size: 11.5, weight: active ? .bold : .medium))
                                    .foregroundStyle(t.isAvailable ? (active ? UI.ink : UI.inkSub) : UI.inkMuted)
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .background(active ? Color.white : Color.white.opacity(0.45), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                            .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(active ? UI.cobalt : UI.outline, lineWidth: active ? 1.4 : 1))
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 12)
            }
            .padding(.bottom, 12)

            Text("项目文件夹")
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundStyle(UI.inkMuted)
                .padding(.horizontal, 14)
                .padding(.bottom, 6)

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 8) {
                    let q = store.searchText.trimmingCharacters(in: .whitespaces).lowercased()
                    if store.tab == .cc {
                        let list = store.ccSessions.filter {
                            q.isEmpty || $0.title.lowercased().contains(q) || $0.projectLabel.lowercased().contains(q)
                        }
                        let grouped = Dictionary(grouping: list) { $0.projectLabel }
                        let keys = grouped.keys.sorted {
                            (grouped[$0] ?? []).reduce(0) { $0 + $1.sizeBytes } > (grouped[$1] ?? []).reduce(0) { $0 + $1.sizeBytes }
                        }
                        ForEach(keys, id: \.self) { proj in
                            let items = grouped[proj] ?? []
                            FolderSection(
                                name: proj,
                                count: items.count,
                                color: UI.folderColor(for: proj),
                                expanded: store.expandedGroups.contains("cc:\(proj)"),
                                toggle: { toggleGroup("cc:\(proj)") }
                            ) {
                                ForEach(items) { s in
                                    let active = store.selectedCcPath == s.path
                                    HStack(spacing: 6) {
                                        Image(systemName: "bubble.left")
                                            .font(.system(size: 10))
                                            .foregroundStyle(active ? UI.cobalt : UI.inkMuted)
                                        Text(s.title.isEmpty ? s.projectLabel : s.title)
                                            .font(.system(size: 12, weight: active ? .semibold : .regular))
                                            .foregroundStyle(UI.ink)
                                            .lineLimit(1)
                                        Spacer(minLength: 4)
                                        if store.linkedCcPaths.contains(s.path) {
                                            Circle().fill(UI.mint).frame(width: 7, height: 7).help("已绑定实时同步")
                                        }
                                        Text(fmtShort(s.sizeBytes))
                                            .font(.system(size: 10.5, design: .rounded))
                                            .foregroundStyle(UI.inkMuted)
                                        if s.busy { Circle().fill(UI.coral).frame(width: 6, height: 6) }
                                    }
                                    .padding(.horizontal, 9)
                                    .padding(.vertical, 6)
                                    .background(active ? UI.cobaltSoft : Color.clear, in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                                    .overlay(RoundedRectangle(cornerRadius: 7, style: .continuous).strokeBorder(active ? UI.cobalt.opacity(0.35) : .clear, lineWidth: 1))
                                    .contentShape(Rectangle())
                                    .onTapGesture { Task { await store.selectCc(s.path) } }
                                }
                            }
                        }
                    } else {
                        let list = store.agySessions.filter {
                            q.isEmpty || $0.title.lowercased().contains(q) || $0.parentTitle.lowercased().contains(q) || $0.workspace.lowercased().contains(q)
                        }
                        let grouped = Dictionary(grouping: list) { $0.workspace.isEmpty ? "未分组" : $0.workspace }
                        let keys = grouped.keys.sorted {
                            (grouped[$0] ?? []).reduce(0) { $0 + $1.sizeBytes } > (grouped[$1] ?? []).reduce(0) { $0 + $1.sizeBytes }
                        }
                        ForEach(keys, id: \.self) { proj in
                            let rawItems = grouped[proj] ?? []
                            let items: [AgySession] = {
                                let byId = Set(rawItems.map { $0.id })
                                let roots = rawItems.filter { !$0.isSubagent || !byId.contains($0.parentId) }.sorted { $0.sizeBytes > $1.sizeBytes }
                                var out: [AgySession] = []
                                for r in roots {
                                    out.append(r)
                                    out.append(contentsOf: rawItems.filter { $0.isSubagent && $0.parentId == r.id }.sorted { $0.sizeBytes > $1.sizeBytes })
                                }
                                return out
                            }()
                            FolderSection(
                                name: proj,
                                count: items.count,
                                color: UI.folderColor(for: proj),
                                expanded: store.expandedGroups.contains("agy:\(proj)"),
                                toggle: { toggleGroup("agy:\(proj)") }
                            ) {
                                ForEach(items) { s in
                                    let active = store.selectedAgyId == s.id
                                    VStack(alignment: .leading, spacing: 2) {
                                        HStack(spacing: 6) {
                                            if s.isSubagent {
                                                Text("↳ 所属: \(s.parentTitle.isEmpty ? String(s.parentId.prefix(8)) : s.parentTitle)")
                                                    .font(.system(size: 11, weight: .medium))
                                                    .foregroundStyle(Color(hex: 0xB86A00))
                                                    .lineLimit(1)
                                            } else {
                                                Image(systemName: "bubble.left.fill")
                                                    .font(.system(size: 9.5))
                                                    .foregroundStyle(active ? UI.cobalt : UI.inkMuted)
                                                Text(s.displayTitle)
                                                    .font(.system(size: 12, weight: active ? .semibold : .regular))
                                                    .foregroundStyle(UI.ink)
                                                    .lineLimit(1)
                                            }
                                            Spacer(minLength: 4)
                                            if store.linkedAgyIds.contains(s.id) {
                                                Circle().fill(UI.mint).frame(width: 7, height: 7).help("已绑定实时同步")
                                            }
                                            if s.errors > 0 {
                                                Text("\(s.errors)")
                                                    .font(.system(size: 10.5, weight: .bold, design: .rounded))
                                                    .foregroundStyle(UI.coral)
                                            } else {
                                                Text(fmtShort(s.sizeBytes))
                                                    .font(.system(size: 10.5, design: .rounded))
                                                    .foregroundStyle(UI.inkMuted)
                                            }
                                        }
                                    }
                                    .padding(.leading, s.isSubagent ? 20 : 9)
                                    .padding(.trailing, 8)
                                    .padding(.vertical, 6)
                                    .background(active ? UI.cobaltSoft : Color.clear, in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                                    .overlay(RoundedRectangle(cornerRadius: 7, style: .continuous).strokeBorder(active ? UI.cobalt.opacity(0.35) : .clear, lineWidth: 1))
                                    .contentShape(Rectangle())
                                    .onTapGesture { Task { await store.selectAgy(s.id) } }
                                }
                            }
                        }
                    }
                }
                .padding(.horizontal, 10)
                .padding(.bottom, 12)
            }
            .id(store.tab)
        }
        .background(UI.sidebar)
    }

    func toggleGroup(_ key: String) {
        withAnimation(.easeOut(duration: 0.14)) {
            if store.expandedGroups.contains(key) {
                store.expandedGroups.remove(key)
            } else {
                store.expandedGroups.insert(key)
            }
        }
    }
}

struct FolderSection<Content: View>: View {
    let name: String
    let count: Int
    let color: Color
    let expanded: Bool
    let toggle: () -> Void
    @ViewBuilder let content: () -> Content

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            Button(action: toggle) {
                HStack(spacing: 6) {
                    Image(systemName: expanded ? "chevron.down" : "chevron.right")
                        .font(.system(size: 9, weight: .bold))
                        .foregroundStyle(UI.inkMuted)
                        .frame(width: 10)
                    Image(systemName: "folder.fill")
                        .font(.system(size: 12.5))
                        .foregroundStyle(color)
                    Text(name)
                        .font(.system(size: 12.5, weight: .bold))
                        .foregroundStyle(UI.ink)
                        .lineLimit(1)
                    Spacer()
                    Text("\(count)")
                        .font(.system(size: 10.5, weight: .bold, design: .rounded))
                        .foregroundStyle(UI.inkSub)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 1)
                        .background(Color.white, in: Capsule())
                        .overlay(Capsule().strokeBorder(UI.outline, lineWidth: 1))
                }
                .padding(.horizontal, 6)
                .padding(.vertical, 4)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            if expanded {
                VStack(alignment: .leading, spacing: 2) {
                    content()
                }
                .padding(.leading, 6)
            }
        }
    }
}

// MARK: - Center Pane (ALL features visible, zero hidden menus!)

struct ContentPane: View {
    @ObservedObject var store: Store

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if store.tab == .cc {
                if store.selectedCcPath == nil {
                    emptyState("在左侧选择一个 Claude Code 会话")
                } else {
                    ccTop
                    ccTable
                }
            } else {
                if store.selectedAgyId == nil {
                    emptyState("在左侧选择一个 Antigravity 会话")
                } else {
                    agyTop
                    agyTable
                }
            }
        }
        .background(UI.canvas)
        .id(store.tab)
    }

    func emptyState(_ msg: String) -> some View {
        VStack(spacing: 12) {
            MascotIcon(size: 56)
            Text(msg).font(.system(size: 14, weight: .medium)).foregroundStyle(UI.inkSub)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    var ccTop: some View {
        let s = store.selectedCcSession
        let errBytes = store.ccItems.filter { $0.isError || $0.isRefusal }.reduce(Int64(0)) { $0 + $1.bytes }
        let noiseBytes = store.ccItems.filter { $0.isNoise }.reduce(Int64(0)) { $0 + $1.bytes }
        let cleanBytes = max(0, store.ccSizeBytes - errBytes - noiseBytes)
        return VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 10) {
                Text(s?.title ?? "会话")
                    .font(.system(size: 18, weight: .heavy, design: .rounded))
                    .foregroundStyle(UI.ink)
                    .lineLimit(1)
                TypeChip(text: "Claude Code", isError: false)
                if let p = s?.projectLabel {
                    Text(p).font(.system(size: 11, weight: .semibold)).foregroundStyle(UI.inkSub)
                        .padding(.horizontal, 8).padding(.vertical, 3)
                        .background(Color.white, in: Capsule())
                        .overlay(Capsule().strokeBorder(UI.outline, lineWidth: 1))
                }
                Spacer()
            }

            // Slim Meter card
            HStack(spacing: 14) {
                MascotIcon(size: 46)
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        Text("存储健康 · Slim Meter")
                            .font(.system(size: 12.5, weight: .bold))
                            .foregroundStyle(UI.ink)
                        Spacer()
                        Text("\(fmtBytes(store.ccSizeBytes))  ·  \(store.ccActiveCount)/\(store.ccTotalLines) 行  ·  ~\(store.ccActiveTokens) Tokens  ·  \(store.ccErrorCount) 报错")
                            .font(.system(size: 11, weight: .semibold, design: .rounded))
                            .foregroundStyle(UI.inkSub)
                    }
                    SlimMeterBar(cleanBytes: cleanBytes, errorBytes: errBytes, noiseBytes: noiseBytes, scratchBytes: 0)
                }
            }
            .padding(12)
            .background(Color.white, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(UI.outline, lineWidth: 1.2))

            // FULLY EXPOSED colorful action toolbar
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    TactileButton(title: "一键瘦身", icon: "sparkles", bg: UI.cobalt, fg: .white, border: UI.cobalt, disabled: store.isBusy) {
                        Task { await store.ccAutoClean(dryRun: false) }
                    }
                    TactileButton(title: "预览效果", icon: "eye", bg: UI.butterSoft, fg: Color(hex: 0x8F6200), border: UI.butter, disabled: store.isBusy) {
                        Task { await store.ccAutoClean(dryRun: true) }
                    }
                    TactileButton(title: "选中报错", icon: "trash.fill", bg: UI.coral, fg: .white, border: UI.coral, disabled: store.ccErrorCount == 0) {
                        for it in store.ccItems where it.isError || it.isRefusal { store.selectedIds.insert(it.uuid) }
                    }
                    Menu {
                        ForEach(store.ccProjects) { p in
                            Button(p.cwd) { Task { await store.moveCc(to: p) } }
                        }
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "folder.fill").font(.system(size: 11.5))
                            Text("移到项目").font(.system(size: 12, weight: .semibold))
                            Image(systemName: "chevron.down").font(.system(size: 9))
                        }
                        .foregroundStyle(UI.ink)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 7)
                        .background(Color.white, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(UI.outlineStrong, lineWidth: 1.2))
                    }
                    .menuStyle(.borderlessButton)
                    .fixedSize()

                    TactileButton(title: "同步 ↔ AGY", icon: "arrow.left.arrow.right", bg: UI.lavender, fg: UI.lavenderInk, border: UI.lavenderBorder, disabled: store.isBusy) {
                        Task { await store.syncCcToAgy() }
                    }
                    if let cp = store.selectedCcPath, store.linkedCcPaths.contains(cp) {
                        TactileButton(title: "解除绑定", icon: "link.badge.plus", bg: .white, fg: UI.inkSub, border: UI.outline) {
                            Task { await store.unlinkCurrent() }
                        }
                    }
                }
            }

            // Filter pills + options + delete selected
            HStack(spacing: 8) {
                filterPill("全部", store.ccItems.count, store.itemFilter == .all, UI.cobaltSoft, UI.cobalt) { store.itemFilter = .all }
                filterPill("报错", store.ccErrorCount, store.itemFilter == .errors, UI.coralSoft, Color(hex: 0xD4382C)) { store.itemFilter = .errors }
                filterPill("噪音", store.ccNoiseCount, store.itemFilter == .noise, UI.butterSoft, Color(hex: 0x8F6200)) { store.itemFilter = .noise }
                Spacer()
                Toggle("留思考", isOn: $store.ccKeepThinking).toggleStyle(.checkbox).font(.system(size: 11.5)).foregroundStyle(UI.inkSub)
                Toggle("留图片", isOn: $store.ccKeepImages).toggleStyle(.checkbox).font(.system(size: 11.5)).foregroundStyle(UI.inkSub)
                TactileButton(
                    title: "删除选中 (\(store.selectedIds.count))",
                    icon: "trash",
                    bg: UI.coralSoft,
                    fg: Color(hex: 0xD4382C),
                    border: UI.coralBorder,
                    disabled: store.selectedIds.isEmpty || store.isBusy
                ) {
                    store.confirmDeletePrompt = "确定删除选中的 \(store.selectedIds.count) 条消息吗？（自动备份并校验配对）"
                }
            }
        }
        .padding(.horizontal, 18)
        .padding(.top, 14)
        .padding(.bottom, 10)
    }

    var ccTable: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Button {
                    let all = Set(store.filteredCcItems.map { $0.uuid })
                    if !all.isEmpty && all.isSubset(of: store.selectedIds) { store.selectedIds.subtract(all) } else { store.selectedIds.formUnion(all) }
                } label: {
                    SoftCheck(checked: !store.filteredCcItems.isEmpty && Set(store.filteredCcItems.map { $0.uuid }).isSubset(of: store.selectedIds))
                }
                .buttonStyle(.plain)
                Text("#").frame(width: 44, alignment: .leading)
                Text("类型").frame(width: 104, alignment: .leading)
                Text("消息预览").frame(maxWidth: .infinity, alignment: .leading)
                Text("大小").frame(width: 62, alignment: .trailing)
            }
            .font(.system(size: 11, weight: .semibold))
            .foregroundStyle(UI.inkMuted)
            .padding(.horizontal, 20)
            .padding(.vertical, 7)
            .background(Color.white)
            .overlay(alignment: .bottom) { Rectangle().fill(UI.divider).frame(height: 1) }

            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(store.filteredCcItems) { it in
                        let isSel = store.selectedIds.contains(it.uuid)
                        let isView = store.detail?.id == it.uuid
                        let isErr = it.isError || it.isRefusal
                        HStack(spacing: 10) {
                            Button {
                                if isSel { store.selectedIds.remove(it.uuid) } else { store.selectedIds.insert(it.uuid) }
                            } label: { SoftCheck(checked: isSel) }
                            .buttonStyle(.plain)
                            Text(String(format: "%04d", it.pos))
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundStyle(UI.inkMuted)
                                .frame(width: 44, alignment: .leading)
                            TypeChip(text: it.kind, isError: isErr)
                                .frame(width: 104, alignment: .leading)
                            Text(it.preview.isEmpty ? "(空)" : it.preview)
                                .font(.system(size: 12))
                                .foregroundStyle(isErr ? Color(hex: 0xC92A2A) : UI.ink)
                                .lineLimit(1)
                                .frame(maxWidth: .infinity, alignment: .leading)
                            Text(fmtBytes(it.bytes))
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundStyle(UI.inkMuted)
                                .frame(width: 62, alignment: .trailing)
                        }
                        .padding(.horizontal, 20)
                        .padding(.vertical, 8)
                        .background(isView ? UI.lavender.opacity(0.6) : (isErr ? UI.coralSoft.opacity(0.55) : (isSel ? UI.cobaltSoft.opacity(0.55) : Color.white)))
                        .overlay(alignment: .bottom) { Rectangle().fill(UI.divider.opacity(0.75)).frame(height: 1) }
                        .contentShape(Rectangle())
                        .onTapGesture { Task { await store.openCcDetail(it.uuid) } }
                    }
                }
            }
            .background(Color.white)
        }
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(UI.outline, lineWidth: 1.2))
        .padding(.horizontal, 18)
        .padding(.bottom, 12)
    }

    var agyTop: some View {
        let s = store.selectedAgySession
        let scratch = s?.scratchBytes ?? 0
        let errBytes = store.agySteps.filter { $0.isError }.reduce(Int64(0)) { $0 + $1.bytes }
        let cleanBytes = max(0, store.agySizeBytes - errBytes)
        return VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 10) {
                Text(s?.displayTitle ?? "会话")
                    .font(.system(size: 18, weight: .heavy, design: .rounded))
                    .foregroundStyle(UI.ink)
                    .lineLimit(1)
                TypeChip(text: "Antigravity", isError: false)
                if let ws = s?.workspace, !ws.isEmpty {
                    Text(ws).font(.system(size: 11, weight: .semibold)).foregroundStyle(UI.inkSub)
                        .padding(.horizontal, 8).padding(.vertical, 3)
                        .background(Color.white, in: Capsule())
                        .overlay(Capsule().strokeBorder(UI.outline, lineWidth: 1))
                }
                Spacer()
            }

            // Slim Meter card
            HStack(spacing: 14) {
                MascotIcon(size: 46)
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        Text("存储健康 · Slim Meter")
                            .font(.system(size: 12.5, weight: .bold))
                            .foregroundStyle(UI.ink)
                        Spacer()
                        Text("\(fmtBytes(store.agySizeBytes))  ·  \(store.agyTotalSteps) 步  ·  \(store.agyTotalErrors) 报错  ·  \(fmtBytes(scratch)) 临时")
                            .font(.system(size: 11, weight: .semibold, design: .rounded))
                            .foregroundStyle(UI.inkSub)
                    }
                    SlimMeterBar(cleanBytes: cleanBytes, errorBytes: max(errBytes, Int64(store.agyTotalErrors) * 600), noiseBytes: 0, scratchBytes: scratch)
                }
            }
            .padding(12)
            .background(Color.white, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(UI.outline, lineWidth: 1.2))

            // FULLY EXPOSED colorful action toolbar (ALL 6 buttons visible!)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    TactileButton(title: "一键瘦身", icon: "sparkles", bg: UI.cobalt, fg: .white, border: UI.cobalt, disabled: store.agyTotalErrors == 0 || store.isBusy) {
                        Task { await store.agyAutoOptimize() }
                    }
                    TactileButton(title: "清除报错", icon: "trash.fill", bg: UI.coral, fg: .white, border: UI.coral, disabled: store.agyTotalErrors == 0 || store.isBusy) {
                        Task { await store.agyAutoOptimize() }
                    }
                    TactileButton(title: "回滚一轮", icon: "arrow.uturn.backward", bg: UI.butterSoft, fg: Color(hex: 0x8F6200), border: UI.butter, disabled: store.isBusy) {
                        Task { await store.agyRollback() }
                    }
                    TactileButton(title: "清 Scratch", icon: "paintbrush.fill", bg: UI.mintSoft, fg: Color(hex: 0x0D8A58), border: UI.mintBorder, disabled: scratch == 0 || store.isBusy) {
                        Task { await store.agyCleanScratch() }
                    }
                    Menu {
                        ForEach(store.agyProjects) { p in
                            Button(p.label) { Task { await store.moveAgy(to: p) } }
                        }
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "folder.fill").font(.system(size: 11.5))
                            Text("移到项目").font(.system(size: 12, weight: .semibold))
                            Image(systemName: "chevron.down").font(.system(size: 9))
                        }
                        .foregroundStyle(UI.ink)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 7)
                        .background(Color.white, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(UI.outlineStrong, lineWidth: 1.2))
                    }
                    .menuStyle(.borderlessButton)
                    .fixedSize()

                    TactileButton(title: "同步 ↔ CC", icon: "arrow.left.arrow.right", bg: UI.lavender, fg: UI.lavenderInk, border: UI.lavenderBorder, disabled: store.isBusy) {
                        Task { await store.syncAgyToCc() }
                    }
                    if let ai = store.selectedAgyId, store.linkedAgyIds.contains(ai) {
                        TactileButton(title: "解除绑定", icon: "link.badge.plus", bg: .white, fg: UI.inkSub, border: UI.outline) {
                            Task { await store.unlinkCurrent() }
                        }
                    }
                }
            }

            HStack(spacing: 8) {
                filterPill("全部", store.agyTotalSteps, !store.agyOnlyErrors, UI.cobaltSoft, UI.cobalt) {
                    if let id = store.selectedAgyId { Task { await store.selectAgy(id, onlyErrors: false) } }
                }
                filterPill("报错", store.agyTotalErrors, store.agyOnlyErrors, UI.coralSoft, Color(hex: 0xD4382C)) {
                    if let id = store.selectedAgyId { Task { await store.selectAgy(id, onlyErrors: true) } }
                }
                Spacer()
                TactileButton(
                    title: "全选报错 (\(store.agySteps.filter { $0.isError }.count))",
                    icon: "checkmark.square",
                    bg: .white,
                    fg: UI.inkSub,
                    border: UI.outline,
                    disabled: store.agySteps.filter { $0.isError }.isEmpty
                ) {
                    for st in store.agySteps where st.isError { store.selectedIds.insert(String(st.idx)) }
                }
                TactileButton(
                    title: "删除选中 (\(store.selectedIds.count))",
                    icon: "trash",
                    bg: UI.coralSoft,
                    fg: Color(hex: 0xD4382C),
                    border: UI.coralBorder,
                    disabled: store.selectedIds.isEmpty || store.isBusy
                ) {
                    store.confirmDeletePrompt = "确定删除选中的 \(store.selectedIds.count) 个步骤并重编全套索引吗？（自动备份 .db）"
                }
            }
        }
        .padding(.horizontal, 18)
        .padding(.top, 14)
        .padding(.bottom, 10)
    }

    var agyTable: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Button {
                    let all = Set(store.filteredAgySteps.map { String($0.idx) })
                    if !all.isEmpty && all.isSubset(of: store.selectedIds) { store.selectedIds.subtract(all) } else { store.selectedIds.formUnion(all) }
                } label: {
                    SoftCheck(checked: !store.filteredAgySteps.isEmpty && Set(store.filteredAgySteps.map { String($0.idx) }).isSubset(of: store.selectedIds))
                }
                .buttonStyle(.plain)
                Text("#").frame(width: 50, alignment: .leading)
                Text("类型").frame(width: 112, alignment: .leading)
                Text("消息预览").frame(maxWidth: .infinity, alignment: .leading)
                Text("大小").frame(width: 62, alignment: .trailing)
            }
            .font(.system(size: 11, weight: .semibold))
            .foregroundStyle(UI.inkMuted)
            .padding(.horizontal, 20)
            .padding(.vertical, 7)
            .background(Color.white)
            .overlay(alignment: .bottom) { Rectangle().fill(UI.divider).frame(height: 1) }

            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(store.filteredAgySteps) { st in
                        let key = String(st.idx)
                        let isSel = store.selectedIds.contains(key)
                        let isView = store.detail?.id == key
                        HStack(spacing: 10) {
                            Button {
                                if isSel { store.selectedIds.remove(key) } else { store.selectedIds.insert(key) }
                            } label: { SoftCheck(checked: isSel) }
                            .buttonStyle(.plain)
                            Text(String(format: "%05d", st.idx))
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundStyle(UI.inkMuted)
                                .frame(width: 50, alignment: .leading)
                            TypeChip(text: st.typeName, isError: st.isError)
                                .frame(width: 112, alignment: .leading)
                            Text(st.preview.isEmpty ? "(无文本摘要)" : st.preview)
                                .font(.system(size: 12))
                                .foregroundStyle(st.isError ? Color(hex: 0xC92A2A) : UI.ink)
                                .lineLimit(1)
                                .frame(maxWidth: .infinity, alignment: .leading)
                            Text(fmtBytes(st.bytes))
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundStyle(UI.inkMuted)
                                .frame(width: 62, alignment: .trailing)
                        }
                        .padding(.horizontal, 20)
                        .padding(.vertical, 8)
                        .background(isView ? UI.lavender.opacity(0.6) : (st.isError ? UI.coralSoft.opacity(0.55) : (isSel ? UI.cobaltSoft.opacity(0.55) : Color.white)))
                        .overlay(alignment: .bottom) { Rectangle().fill(UI.divider.opacity(0.75)).frame(height: 1) }
                        .contentShape(Rectangle())
                        .onTapGesture { Task { await store.openAgyDetail(st.idx) } }
                    }
                }
            }
            .background(Color.white)
        }
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(UI.outline, lineWidth: 1.2))
        .padding(.horizontal, 18)
        .padding(.bottom, 12)
    }

    func filterPill(_ title: String, _ count: Int, _ active: Bool, _ bg: Color, _ fg: Color, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 4) {
                Text(title).font(.system(size: 11.5, weight: .bold))
                Text("\(count)").font(.system(size: 10.5, weight: .semibold, design: .rounded)).opacity(0.85)
            }
            .foregroundStyle(active ? fg : UI.inkSub)
            .padding(.horizontal, 11)
            .padding(.vertical, 5)
            .background(active ? bg : Color.white, in: Capsule())
            .overlay(Capsule().strokeBorder(active ? fg.opacity(0.5) : UI.outline, lineWidth: 1.2))
        }
        .buttonStyle(.plain)
    }
}

// MARK: - Right Stationery Card Inspector

struct InspectorPane: View {
    @ObservedObject var store: Store

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                HStack(spacing: 6) {
                    Image(systemName: "doc.text.fill").foregroundStyle(UI.inkSub)
                    Text("消息详情")
                        .font(.system(size: 14.5, weight: .heavy, design: .rounded))
                        .foregroundStyle(UI.ink)
                }
                Spacer()
                HStack(spacing: 6) {
                    Button { Task { await store.navigateDetail(delta: -1) } } label: {
                        Text("< 上一条")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(UI.inkSub)
                            .padding(.horizontal, 9)
                            .padding(.vertical, 4)
                            .background(Color.white, in: Capsule())
                            .overlay(Capsule().strokeBorder(UI.outline, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                    Button { Task { await store.navigateDetail(delta: 1) } } label: {
                        Text("下一条 >")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(UI.inkSub)
                            .padding(.horizontal, 9)
                            .padding(.vertical, 4)
                            .background(Color.white, in: Capsule())
                            .overlay(Capsule().strokeBorder(UI.outline, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 16)
            .padding(.top, 14)
            .padding(.bottom, 10)

            if let d = store.detail {
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        HStack(spacing: 8) {
                            TypeChip(text: d.badgeText, isError: d.isError)
                            Text(d.indexLabel).font(.system(size: 11, design: .monospaced)).foregroundStyle(UI.inkMuted)
                            Spacer()
                            Text(d.meta).font(.system(size: 10.5)).foregroundStyle(UI.inkMuted).lineLimit(1)
                        }

                        ForEach(d.sections) { sec in
                            VStack(alignment: .leading, spacing: 6) {
                                HStack {
                                    Text(sec.label)
                                        .font(.system(size: 12, weight: .bold))
                                        .foregroundStyle(sec.isError ? Color(hex: 0xC92A2A) : UI.ink)
                                    Spacer()
                                    Button {
                                        NSPasteboard.general.clearContents()
                                        NSPasteboard.general.setString(sec.text, forType: .string)
                                        store.setStatus("已复制到剪贴板")
                                    } label: {
                                        HStack(spacing: 3) {
                                            Image(systemName: "doc.on.doc")
                                            Text("复制")
                                        }
                                        .font(.system(size: 10.5, weight: .semibold))
                                        .foregroundStyle(UI.inkSub)
                                        .padding(.horizontal, 8)
                                        .padding(.vertical, 3)
                                        .background(Color.white, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                                        .overlay(RoundedRectangle(cornerRadius: 6, style: .continuous).strokeBorder(UI.outline, lineWidth: 1))
                                    }
                                    .buttonStyle(.plain)
                                }
                                Text(sec.text)
                                    .font(.system(size: 11.5, design: .monospaced))
                                    .foregroundStyle(sec.isError ? Color(hex: 0xC92A2A) : UI.ink)
                                    .textSelection(.enabled)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .padding(11)
                                    .background(sec.isError ? UI.coralSoft.opacity(0.6) : UI.codeBg, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                                    .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(sec.isError ? UI.coralBorder : UI.outline, lineWidth: 1))
                            }
                        }
                    }
                    .padding(14)
                    .background(Color.white, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(UI.outline, lineWidth: 1.2))
                    .padding(.horizontal, 14)
                }

                HStack(spacing: 10) {
                    Button {
                        store.selectedIds.remove(d.id)
                        store.setStatus("已保留此消息")
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "checkmark")
                            Text("保留").fontWeight(.bold)
                        }
                        .font(.system(size: 13))
                        .foregroundStyle(Color(hex: 0x0D8A58))
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 9)
                        .background(UI.mintSoft, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(UI.mintBorder, lineWidth: 1.2))
                    }
                    .buttonStyle(.plain)

                    Button {
                        store.selectedIds = [d.id]
                        store.confirmDeletePrompt = "确定删除当前查看的这一条记录吗？（自动备份）"
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "trash")
                            Text("删掉它").fontWeight(.bold)
                        }
                        .font(.system(size: 13))
                        .foregroundStyle(Color(hex: 0xD4382C))
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 9)
                        .background(UI.coralSoft, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(UI.coralBorder, lineWidth: 1.2))
                    }
                    .buttonStyle(.plain)
                }
                .padding(14)
            } else {
                VStack(spacing: 10) {
                    MascotIcon(size: 46)
                    Text("点击任意一条消息查看详情")
                        .font(.system(size: 12.5))
                        .foregroundStyle(UI.inkMuted)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .background(UI.sidebar)
    }
}

// MARK: - Root

struct RootView: View {
    @StateObject private var store = Store()

    var body: some View {
        VStack(spacing: 0) {
            TopBar(store: store)

            HStack(spacing: 0) {
                SidebarView(store: store)
                    .frame(width: 268)
                Rectangle().fill(UI.divider).frame(width: 1)
                ContentPane(store: store)
                    .frame(minWidth: 520, maxWidth: .infinity, maxHeight: .infinity)
                Rectangle().fill(UI.divider).frame(width: 1)
                InspectorPane(store: store)
                    .frame(width: 318)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)

            HStack(spacing: 8) {
                if store.isBusy {
                    ProgressView().controlSize(.mini)
                } else {
                    Circle().fill(store.statusIsError ? UI.coral : UI.mint).frame(width: 7, height: 7)
                }
                Text(store.statusText)
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(store.statusIsError ? Color(hex: 0xC92A2A) : UI.inkSub)
                    .lineLimit(1)
                Spacer()
                Text("自动备份 · 索引校验 · 安全退出保护")
                    .font(.system(size: 10.5))
                    .foregroundStyle(UI.inkMuted)
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 5)
            .background(UI.canvas)
            .overlay(alignment: .top) { Rectangle().fill(UI.divider).frame(height: 1) }
        }
        .background(UI.canvas)
        .preferredColorScheme(.light)
        .alert(
            "确认删除",
            isPresented: Binding(
                get: { store.confirmDeletePrompt != nil },
                set: { if !$0 { store.confirmDeletePrompt = nil } }
            ),
            actions: {
                Button("取消", role: .cancel) { store.confirmDeletePrompt = nil }
                Button("删掉它", role: .destructive) {
                    store.confirmDeletePrompt = nil
                    Task { await store.deleteSelected() }
                }
            },
            message: { Text(store.confirmDeletePrompt ?? "") }
        )
        .alert(
            "检测到 Antigravity 正在运行",
            isPresented: $store.showQuitAgyAlert,
            actions: {
                Button("取消", role: .cancel) { store.showQuitAgyAlert = false }
                Button("关闭并继续") {
                    Task { await store.confirmQuitAgyAndRun() }
                }
            },
            message: { Text("为避免数据库索引错位或 WAL 冲突，建议先优雅关闭 Antigravity，修改完成后会自动帮你重新打开。") }
        )
        .task { await store.loadAll() }
        .onDisappear {
            if store.liveSyncOn { store.toggleLiveSync() }
        }
    }
}

@main
struct SessionSlimApp: App {
    var body: some Scene {
        WindowGroup {
            RootView()
                .frame(minWidth: 1100, minHeight: 680)
        }
        .windowStyle(.hiddenTitleBar)
        .defaultSize(width: 1320, height: 820)
    }
}
