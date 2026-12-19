import UIKit
import CoreHaptics

// 指で押すもの
private enum Key: String, CaseIterable {
    case fire, aim, jump, reload, act, smoke, flash, drop, board, pause

    // Assets.xcassets/Keys の絵。act は、できることに合わせて変わる
    var icon: String {
        switch self {
        case .act: "plant"
        default: rawValue
        }
    }

    var size: CGFloat {
        switch self {
        case .fire: 84
        case .aim, .jump, .reload: 58
        case .board, .pause: 44
        default: 50
        }
    }
}

private let WHEEL = "wheel" // 配置を覚えるときの、武器のホイールの名前

// 指ごとの役目
private enum Role {
    case stick(CGPoint) // 触れた所を中心にする
    case look
    case key(Key)
    case wheel(start: CGFloat, from: CGFloat) // 触れた高さと、そのときのホイールの位置
    case menu
    case move(String, CGPoint) // 配置を変えている部品と、指から部品の真ん中までのずれ
}

// 丸いボタン
private final class KeyView: UIView {
    let image = UIImageView()

    init(icon: String, size: CGFloat) {
        super.init(frame: CGRect(x: 0, y: 0, width: size, height: size))
        layer.cornerRadius = size / 2
        layer.borderWidth = 1
        layer.borderColor = UIColor(white: 1, alpha: 0.35).cgColor
        isUserInteractionEnabled = false
        image.image = UIImage(named: icon)
        image.tintColor = .white
        image.contentMode = .scaleAspectFit
        image.frame = bounds.insetBy(dx: size * 0.25, dy: size * 0.25)
        addSubview(image)
        lit(false)
    }

    required init?(coder: NSCoder) { fatalError() }

    func lit(_ on: Bool) {
        backgroundColor = UIColor(white: on ? 1 : 0, alpha: on ? 0.3 : 0.28)
    }
}

// 右端の、縦にスライドして武器を選ぶホイール
private final class Wheel: UIView {
    static let slot: CGFloat = 44
    var position: CGFloat = 0 // 真ん中にある武器の番号（0〜3）。間の値もとる
    private var icons: [UIImageView] = []
    private let band = UIView()

    init(icons names: [String]) {
        super.init(frame: .zero)
        clipsToBounds = true
        layer.cornerRadius = 10
        layer.borderWidth = 1
        layer.borderColor = UIColor(white: 1, alpha: 0.35).cgColor
        backgroundColor = UIColor(white: 0, alpha: 0.28)
        isUserInteractionEnabled = false
        band.backgroundColor = UIColor(white: 1, alpha: 0.18)
        addSubview(band)
        for name in names {
            let icon = UIImageView(image: UIImage(named: name))
            icon.tintColor = .white
            icon.contentMode = .scaleAspectFit
            addSubview(icon)
            icons.append(icon)
        }
    }

    required init?(coder: NSCoder) { fatalError() }

    // 真ん中の帯に position の武器が来るように並べる
    func arrange() {
        let mid = bounds.midY
        band.frame = CGRect(x: 0, y: mid - Wheel.slot / 2, width: bounds.width, height: Wheel.slot)
        for (i, icon) in icons.enumerated() {
            let away = CGFloat(i) - position
            icon.frame = CGRect(x: 4, y: mid + away * Wheel.slot - Wheel.slot / 2, width: bounds.width - 8, height: Wheel.slot).insetBy(dx: 0, dy: 4)
            icon.alpha = max(0.2, 1 - abs(away) * 0.45)
        }
    }

    // 触れた高さにある武器の番号
    func index(at y: CGFloat) -> Int {
        Int((position + (y - bounds.midY) / Wheel.slot).rounded()).clamped(0, icons.count - 1)
    }
}

private extension Comparable {
    func clamped(_ low: Self, _ high: Self) -> Self { min(max(self, low), high) }
}

// 発砲と着弾は同じ枚で決まる。着弾を少し遅らせて反動と分ける
private final class CombatHaptics {
    private enum Cue: CaseIterable {
        case pistol, rifle, sniper, hit, head, kill, ace, blast, flash, magazineOut, magazineIn, bolt, objective

        case rise, climb, peak, fall, gain, promote, loss

        var curves: [CHHapticParameterCurve] {
            guard self == .sniper else { return [] }
            return [CHHapticParameterCurve(parameterID: .hapticIntensityControl, controlPoints: [
                .init(relativeTime: 0, value: 1),
                .init(relativeTime: 0.025, value: 1),
                .init(relativeTime: 0.07, value: 0.72),
                .init(relativeTime: 0.12, value: 0.32),
                .init(relativeTime: 0.16, value: 0.09),
                .init(relativeTime: 0.2, value: 0)
            ], relativeTime: 0)]
        }

        var events: [CHHapticEvent] {
            func pulse(_ time: Double, _ force: Float, _ sharpness: Float, _ duration: Double = 0) -> CHHapticEvent {
                CHHapticEvent(eventType: duration == 0 ? .hapticTransient : .hapticContinuous,
                              parameters: [.init(parameterID: .hapticIntensity, value: force),
                                           .init(parameterID: .hapticSharpness, value: sharpness)],
                              relativeTime: time, duration: duration)
            }
            switch self {
            case .rise: return [pulse(0, 0.22, 0.45)]
            case .climb: return [pulse(0, 0.38, 0.65)]
            case .peak: return [pulse(0, 0.56, 0.85)]
            case .fall: return [pulse(0, 0.22, 0.1)]
            case .loss: return [pulse(0, 0.42, 0.08, 0.065)]
            case .gain, .promote:
                // 短い打撃と低い振動を重ねる。昇格は一拍空けてもう一度強く揺らす
                let big = self == .promote
                var burst = [pulse(0, big ? 1 : 0.75, 0.9)]
                for i in 0..<(big ? 10 : 4) {
                    let t = Double(i) * 0.046 + (i >= 6 ? 0.055 : 0)
                    let force: Float = big ? 1 : 0.62
                    burst.append(pulse(t, force, 0.14, 0.032))
                    burst.append(pulse(t + 0.006, force * 0.8, 0.68))
                }
                return burst
            case .pistol: return [pulse(0, 0.38, 0.85)]
            case .rifle: return [pulse(0, 0.55, 0.65)]
            case .sniper:
                return [pulse(0, 1, 0.65), pulse(0, 1, 0.06, 0.2)]
            case .hit: return [pulse(0.032, 0.85, 0.14)]
            case .head: return [pulse(0.032, 1, 0.18), pulse(0.055, 0.75, 1)]
            case .kill: return [pulse(0.08, 0.9, 0.35)]
            case .ace:
                // うねりを二度。二度目を長く引く
                return [0.14, 0.53].flatMap { start in
                    [pulse(start, 0.5, 0.08, 0.055), pulse(start + 0.055, 1, 0.24, 0.16),
                     pulse(start + 0.215, 0.6, 0.06, start < 0.5 ? 0.075 : 0.16)]
                }
            case .blast:
                return [pulse(0, 1, 0.75), pulse(0, 1, 0.08, 0.2),
                        pulse(0.2, 0.65, 0.04, 0.18), pulse(0.38, 0.32, 0, 0.22)]
            case .flash: return [pulse(0, 0.24, 1)]
            case .magazineOut: return [pulse(0, 0.2, 0.7)]
            case .magazineIn: return [pulse(0, 0.46, 0.45)]
            case .bolt: return [pulse(0, 0.32, 0.8), pulse(0.065, 0.5, 0.7)]
            case .objective: return [pulse(0, 0.4, 0.6), pulse(0.11, 0.75, 0.85)]
            }
        }
    }

    private let supported = CHHapticEngine.capabilitiesForHardware().supportsHaptics
    private let queue = DispatchQueue(label: "varm.haptics", qos: .userInteractive)
    private var playing = false
    private var engine: CHHapticEngine?
    private var players: [Cue: CHHapticPatternPlayer] = [:]

    // エンジンの起動とパターンの準備は描画を待たせない
    private func prepare() throws {
        guard engine == nil else { return }
        let device = try CHHapticEngine()
        device.playsHapticsOnly = true
        let reset = { [weak self, weak device] in
            self?.queue.async { [weak self, weak device] in
                guard let self, self.engine === device else { return }
                self.players.removeAll()
                self.engine = nil
            }
        }
        device.stoppedHandler = { _ in reset() }
        device.resetHandler = { reset() }
        try device.start()
        var ready: [Cue: CHHapticPatternPlayer] = [:]
        for cue in Cue.allCases {
            let pattern = try CHHapticPattern(events: cue.events, parameterCurves: cue.curves)
            ready[cue] = try device.makePlayer(with: pattern)
        }
        engine = device
        players = ready
    }

    func update(_ h: Haptics, active: Bool) {
        guard supported else { return }
        let changed = playing != active
        playing = active
        guard changed || h.shot != 0 || h.hit || h.blast || h.flash || h.magazine_out || h.magazine_in || h.bolt || h.objective
                || h.rank_tick != 0 || h.gained || h.promoted || h.lost else { return }
        queue.async { [self] in
            guard active else {
                players.removeAll()
                engine?.stop(completionHandler: nil)
                engine = nil
                return
            }
            do {
                try prepare()
                func play(_ cue: Cue) throws { try players[cue]?.start(atTime: CHHapticTimeImmediate) }
                if h.blast { try play(.blast) }
                else if h.flash { try play(.flash) }
                switch h.shot {
                case 1: try play(.rifle)
                case 2: try play(.sniper)
                case 3: try play(.pistol)
                default: break
                }
                if h.hit { try play(h.head ? .head : .hit) }
                if h.kill { try play(.kill) }
                if h.ace { try play(.ace) }
                if h.magazine_out { try play(.magazineOut) }
                if h.magazine_in { try play(.magazineIn) }
                if h.bolt { try play(.bolt) }
                if h.objective { try play(.objective) }
                switch h.rank_tick {
                case 1: try play(.rise)
                case 2: try play(.climb)
                case 3: try play(.peak)
                case 4: try play(.fall)
                default: break
                }
                if h.gained { try play(.gain) }
                if h.promoted { try play(.promote) }
                if h.lost { try play(.loss) }
            } catch {
                players.removeAll()
                engine = nil
            }
        }
    }
}

final class GameView: UIView {
    private let combat = CombatHaptics()
    override class var layerClass: AnyClass { CAMetalLayer.self }

    private var game: OpaquePointer?
    private var failed = false
    private var link: CADisplayLink?
    private var last: CFTimeInterval = 0
    private var active = true
    private var size = (0, 0) // 描く画面の画素
    private let japanese = Locale.preferredLanguages.first?.hasPrefix("ja") ?? false

    private var roles: [ObjectIdentifier: (role: Role, touch: UITouch)] = [:]
    private var look = CGPoint.zero // 前の枚から指が動いた量（ポイント）
    private var pressed: Set<Key> = []
    private var chosen: Int32 = 0 // この枚で選んだ武器の番号
    private var tap: CGPoint?
    private var scroll: CGFloat = 0

    private var keys: [Key: KeyView] = [:]
    private let wheel: Wheel
    private var picked = 0 // ホイールで選んでいる武器の番号（0〜3）
    private let ring = UIView()
    private let knob = UIView()
    private let radius: CGFloat = 50

    // 配置を変える画面
    private var editing = false
    private var places: [String: CGPoint] = [:] // 部品の真ん中。画面の幅と高さに対する割合
    private var placed = CGSize.zero // places が、どの大きさの画面の配置か
    private let shade = UIView()
    private let done = KeyView(icon: "done", size: 48)
    private let reset = KeyView(icon: "reset", size: 48)

    override init(frame: CGRect) {
        wheel = Wheel(icons: ["rifle", "sniper", "pistol", "deck"])
        super.init(frame: frame)
        isMultipleTouchEnabled = true
        backgroundColor = .black
        shade.backgroundColor = UIColor(white: 0, alpha: 0.45)
        shade.isUserInteractionEnabled = false
        shade.isHidden = true
        addSubview(shade)
        addSubview(wheel)
        wheel.isHidden = true
        for key in Key.allCases {
            let view = KeyView(icon: key.icon, size: key.size)
            view.isHidden = true
            addSubview(view)
            keys[key] = view
        }
        for view in [done, reset] {
            view.isHidden = true
            addSubview(view)
        }
        for (view, alpha) in [(ring, 0.35), (knob, 0.6)] {
            view.layer.borderColor = UIColor(white: 1, alpha: alpha).cgColor
            view.layer.borderWidth = 1
            view.isUserInteractionEnabled = false
            view.isHidden = true
            addSubview(view)
        }
        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(resign), name: UIApplication.willResignActiveNotification, object: nil)
        center.addObserver(self, selector: #selector(resume), name: UIApplication.didBecomeActiveNotification, object: nil)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        link?.invalidate()
        link = nil
        if window != nil {
            let link = CADisplayLink(target: self, selector: #selector(frame(_:)))
            let most = Float(window?.screen.maximumFramesPerSecond ?? 60)
            link.preferredFrameRateRange = CAFrameRateRange(minimum: min(60, most), maximum: most, preferred: most)
            link.add(to: .main, forMode: .common)
            self.link = link
        }
    }

    // 横 1704 × 縦 788 ほどで描く。HUD は 1280 × 800 の窓に合わせてある
    private func pixels() -> (Int, Int) {
        let scale = min(traitCollection.displayScale, 820 / max(bounds.height, 1))
        return (Int(bounds.width * scale) / 4 * 4, Int(bounds.height * scale) / 4 * 4)
    }

    // カメラの穴。iOS は位置を教えないので、片側だけの切り欠きは、その側の角にある、切り欠きの幅の四角とみなす
    // 左なら上の角、右なら下の角にある（iPhone Duo の閉じた画面）
    private var hole: CGRect? {
        let (left, right) = (safeAreaInsets.left, safeAreaInsets.right)
        guard (left == 0) != (right == 0) else { return nil }
        return left > 0 ? CGRect(x: 0, y: 0, width: left, height: left) : CGRect(x: bounds.width - right, y: bounds.height - right, width: right, height: right)
    }

    // ボタンを置く範囲。穴なら横いっぱいに使って穴だけよけ、両側の切り欠きならその内側に置く
    private var area: CGRect {
        hole != nil ? bounds : bounds.inset(by: UIEdgeInsets(top: 0, left: safeAreaInsets.left, bottom: 0, right: safeAreaInsets.right))
    }

    // はじめの配置。撃つボタンのまわりに弧を描いて並べ、右端にホイールを置く
    private func standard() -> [String: CGPoint] {
        let inset = safeAreaInsets
        let right = area.maxX - 16
        let bottom = bounds.height - max(inset.bottom, 8) - 44 // 下の弾の数を隠さない
        let wheel = CGPoint(x: right - 28, y: (bounds.height * 0.3 + bottom) / 2)
        let fire = CGPoint(x: right - 56 - 14 - 42, y: bottom - 42)
        let around = { (far: CGFloat, degrees: CGFloat) in
            CGPoint(x: fire.x + far * cos(degrees * .pi / 180), y: fire.y - far * sin(degrees * .pi / 180))
        }
        let left = area.minX + 8
        var places: [String: CGPoint] = [
            WHEEL: wheel,
            Key.fire.rawValue: fire,
            Key.aim.rawValue: around(104, 180),
            Key.reload.rawValue: around(104, 135),
            Key.jump.rawValue: around(104, 90),
            Key.act.rawValue: around(178, 180),
            Key.smoke.rawValue: around(178, 150),
            Key.flash.rawValue: around(178, 120),
            Key.drop.rawValue: around(178, 90),
            // 右上はキル表示が出るので、ミニマップの下に置く
            Key.pause.rawValue: CGPoint(x: left + 22, y: bounds.height * 0.36 + 22),
            Key.board.rawValue: CGPoint(x: left + 22 + 44 + 10, y: bounds.height * 0.36 + 22),
        ]
        for (name, at) in places {
            places[name] = CGPoint(x: (at.x - area.minX) / area.width, y: at.y / bounds.height)
        }
        return places
    }

    // 配置は、画面の大きさごとに覚える
    private func remembered(_ size: CGSize) -> String {
        "layout-\(Int(size.width))x\(Int(size.height))"
    }

    private func save() {
        UserDefaults.standard.set(places.mapValues { [Double($0.x), Double($0.y)] }, forKey: remembered(placed))
    }

    private func place(_ name: String) -> CGPoint {
        let at = places[name] ?? standard()[name] ?? .zero
        return CGPoint(x: area.minX + at.x * area.width, y: at.y * bounds.height)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.width > 0 else { return }
        if bounds.size != placed {
            if editing {
                save()
            }
            placed = bounds.size
            let saved = UserDefaults.standard.dictionary(forKey: remembered(placed)) as? [String: [Double]] ?? [:]
            places = saved.compactMapValues { $0.count == 2 ? CGPoint(x: $0[0], y: $0[1]) : nil }
        }
        shade.frame = bounds
        for (key, view) in keys {
            view.center = place(key.rawValue)
        }
        wheel.bounds = CGRect(x: 0, y: 0, width: 56, height: Wheel.slot * 5)
        wheel.center = place(WHEEL)
        wheel.arrange()
        // 穴に重なるものは、横へ出す
        if let hole = hole?.insetBy(dx: -8, dy: -8) {
            for view in Array(keys.values) + [wheel] where view.frame.intersects(hole) {
                view.center.x += hole.minX <= 0 ? hole.maxX - view.frame.minX : hole.minX - view.frame.maxX
            }
        }
        done.center = CGPoint(x: area.midX - 34, y: max(safeAreaInsets.top, 8) + 32)
        reset.center = CGPoint(x: area.midX + 34, y: max(safeAreaInsets.top, 8) + 32)
    }

    private func open() {
        let root = Bundle.main.resourceURL!.appendingPathComponent("fps").path
        let save = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0].appendingPathComponent("ranked.txt").path
        let layer = Unmanaged.passUnretained(self.layer).toOpaque()
        game = varm_open(root, save, layer, UInt32(size.0), UInt32(size.1), japanese)
        if game == nil {
            failed = true
            let label = UILabel(frame: bounds.insetBy(dx: 40, dy: 40))
            label.text = varm_error().map { String(cString: $0) }
            label.textColor = .white
            label.numberOfLines = 0
            addSubview(label)
        }
    }

    @objc private func frame(_ link: CADisplayLink) {
        guard bounds.width > 0, !failed else { return }
        size = pixels()
        if game == nil {
            open()
        }
        guard let game else { return }
        let seconds = last == 0 ? 0 : Float(link.timestamp - last)
        last = link.timestamp
        var touch = editing ? Touch() : gather()
        touch.active = active
        let scale = CGFloat(size.0) / bounds.width
        let band = hole == nil ? (safeAreaInsets.left, safeAreaInsets.right) : (0, 0)
        let cut = hole ?? .zero
        varm_frame(game, &touch, UInt32(size.0), UInt32(size.1), UInt32(band.0 * scale), UInt32(band.1 * scale),
                   Float(cut.minX * scale), Float(cut.minY * scale), Float(cut.maxX * scale), Float(cut.maxY * scale), seconds)
        (look, pressed, chosen, tap, scroll) = (.zero, [], 0, nil, scroll.truncatingRemainder(dividingBy: 30))
        if varm_arrange(game) {
            edit(true)
        }
        let aiming = varm_aiming(game)
        combat.update(varm_haptics(game), active: active && !editing && varm_haptics_enabled(game))
        show(aiming, varm_weapon(game), varm_running(game), varm_act(game))
    }

    // 指の様子を、Rust に渡す形にする
    private func gather() -> Touch {
        var t = Touch()
        let scale = bounds.width > 0 ? CGFloat(size.0) / bounds.width : 1
        var held = pressed
        for (role, touch) in roles.values {
            let at = touch.location(in: self)
            switch role {
            case .stick(let origin):
                let (dx, dy) = (at.x - origin.x, at.y - origin.y)
                let length = hypot(dx, dy) / radius
                // 小さく倒すと忍び足、リングの外まで出すと速く走る
                if length > 0.12 {
                    let unit = hypot(dx, dy)
                    t.move_x = Float(dx / unit)
                    t.move_y = Float(-dy / unit)
                    t.walk = length < 0.6
                    t.run = length > 1
                }
            case .key(let key):
                held.insert(key)
            case .menu:
                t.pointing = true
                t.x = Float(at.x * scale)
                t.y = Float(at.y * scale)
            default:
                break
            }
        }
        t.look_x = Float(look.x * scale)
        t.look_y = Float(look.y * scale)
        t.fire = held.contains(.fire)
        t.aim = held.contains(.aim)
        t.jump = held.contains(.jump)
        t.reload = held.contains(.reload)
        t.act = held.contains(.act)
        t.smoke = held.contains(.smoke)
        t.flash = held.contains(.flash)
        t.board = held.contains(.board)
        t.drop = pressed.contains(.drop)
        t.pause = pressed.contains(.pause)
        t.weapon = chosen
        if let tap {
            (t.pointing, t.tap, t.x, t.y) = (true, true, Float(tap.x * scale), Float(tap.y * scale))
        }
        t.wheel = Int32(scroll / 30)
        return t
    }

    // 遊んでいる間と、配置を変えている間だけ、ボタンを出す
    private func show(_ aiming: Bool, _ weapon: Int32, _ fast: Bool, _ act: Int32) {
        let visible = aiming || editing
        let held = Set(roles.values.compactMap { if case .key(let key) = $0.role { key } else { nil } })
        for (key, view) in keys {
            view.isHidden = !visible
            view.lit(held.contains(key))
        }
        // act は、今できることの絵にする。できないときは薄く
        if let view = keys[.act] {
            let icon = editing ? "plant" : ["", "plant", "defuse", "forward"][Int(abs(act))]
            if !icon.isEmpty {
                view.image.image = UIImage(named: icon)
            }
            view.image.alpha = act > 0 || editing ? 1 : 0.4
        }
        wheel.isHidden = !visible
        let turning = roles.values.contains { if case .wheel = $0.role { true } else { false } }
        if !turning {
            // 選んだ武器か、今持っている武器へ寄せる
            if weapon > 0 && !editing {
                picked = Int(weapon) - 1
            }
            wheel.position += (CGFloat(picked) - wheel.position) * 0.35
        }
        wheel.alpha = weapon > 0 || editing ? 1 : 0.4
        wheel.arrange()
        let stick = roles.values.lazy.compactMap { if case .stick(let origin) = $0.role { (origin, $0.touch.location(in: self)) } else { nil } }.first
        ring.isHidden = !aiming || editing || stick == nil
        knob.isHidden = ring.isHidden
        if let (origin, at) = stick {
            ring.frame = CGRect(x: origin.x - radius, y: origin.y - radius, width: 2 * radius, height: 2 * radius)
            ring.layer.cornerRadius = radius
            let (dx, dy) = (at.x - origin.x, at.y - origin.y)
            let length = max(hypot(dx, dy), 1)
            let reach = min(length, radius)
            knob.frame = CGRect(x: origin.x + dx / length * reach - 14, y: origin.y + dy / length * reach - 14, width: 28, height: 28)
            knob.layer.cornerRadius = 14
        }
        ring.backgroundColor = UIColor(white: 1, alpha: fast ? 0.12 : 0)
        knob.backgroundColor = UIColor(white: 1, alpha: fast ? 0.3 : 0)
    }

    private func edit(_ on: Bool) {
        editing = on
        roles = [:]
        shade.isHidden = !on
        done.isHidden = !on
        reset.isHidden = !on
        if !on {
            save()
        }
    }

    private func key(at point: CGPoint) -> Key? {
        keys.first { !$0.value.isHidden && hypot(point.x - $0.value.center.x, point.y - $0.value.center.y) <= $0.key.size / 2 + 6 }?.key
    }

    // 武器を選び替える
    private func pick(_ index: Int) {
        if index != picked {
            picked = index
            chosen = Int32(index + 1)
        }
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        let aiming = game.map { varm_aiming($0) } ?? false
        let sticking = roles.values.contains { if case .stick = $0.role { true } else { false } }
        for touch in touches {
            let at = touch.location(in: self)
            var role: Role
            if editing {
                if done.frame.contains(at) {
                    edit(false)
                    return
                }
                if reset.frame.contains(at) {
                    places = [:]
                    setNeedsLayout()
                    continue
                }
                if let key = key(at: at) {
                    role = .move(key.rawValue, CGPoint(x: place(key.rawValue).x - at.x, y: place(key.rawValue).y - at.y))
                } else if wheel.frame.contains(at) {
                    role = .move(WHEEL, CGPoint(x: wheel.center.x - at.x, y: wheel.center.y - at.y))
                } else {
                    continue
                }
            } else if !aiming {
                role = .menu
                tap = at
            } else if let key = key(at: at) {
                role = .key(key)
                pressed.insert(key)
            } else if wheel.frame.contains(at) {
                role = .wheel(start: at.y, from: CGFloat(picked))
            } else if at.x < area.minX + area.width * 0.45 && !sticking {
                role = .stick(at)
            } else {
                role = .look
            }
            roles[ObjectIdentifier(touch)] = (role, touch)
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            guard let (role, _) = roles[ObjectIdentifier(touch)] else { continue }
            let (at, before) = (touch.location(in: self), touch.previousLocation(in: self))
            switch role {
            // 撃ちながら、構えながら、同じ指で向きを変えられる
            case .look, .key(.fire), .key(.aim):
                look.x += at.x - before.x
                look.y += at.y - before.y
            case .wheel(let start, let from):
                // 上へなぞると次の武器
                wheel.position = (from - (at.y - start) / Wheel.slot).clamped(0, 3)
                pick(Int(wheel.position.rounded()))
            case .menu:
                scroll += before.y - at.y // 上へなぞると下へ進む
            case .move(let name, let offset):
                // 10 ポイントの格子に合わせて動かす
                let snap = { (v: CGFloat) in (v / 10).rounded() * 10 }
                let moved = CGPoint(x: snap(at.x + offset.x).clamped(area.minX, area.maxX), y: snap(at.y + offset.y).clamped(0, bounds.height))
                places = places.isEmpty ? standard() : places
                places[name] = CGPoint(x: (moved.x - area.minX) / area.width, y: moved.y / bounds.height)
                setNeedsLayout()
            default:
                break
            }
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            // ホイールは、なぞらずに触れたら、その武器を選ぶ
            if case .wheel(let start, _)? = roles[ObjectIdentifier(touch)]?.role, abs(touch.location(in: self).y - start) < 6 {
                pick(wheel.index(at: touch.location(in: wheel).y))
            }
            roles[ObjectIdentifier(touch)] = nil
        }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            roles[ObjectIdentifier(touch)] = nil
        }
    }

    // 裏に回る前に 1 枚描いて、試合を止める
    @objc private func resign() {
        active = false
        roles = [:]
        if let link { frame(link) }
        link?.isPaused = true
    }

    @objc private func resume() {
        active = true
        last = 0
        link?.isPaused = false
    }
}
