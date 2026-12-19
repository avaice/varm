import SwiftUI

@main
struct VARM: App {
    var body: some Scene {
        WindowGroup {
            Screen().ignoresSafeArea()
                .statusBarHidden()
                .persistentSystemOverlays(.hidden)
                .defersSystemGestures(on: .all)
        }
    }
}

struct Screen: UIViewRepresentable {
    func makeUIView(context: Context) -> GameView { GameView() }
    func updateUIView(_ view: GameView, context: Context) {}
}
